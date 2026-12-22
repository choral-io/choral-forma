use forma_core::{
    Diagnostic, DiagnosticSeverity, OperationStatus, check_workspace, discover_workspace,
    load_workspace,
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

struct Workspace(PathBuf);

impl Workspace {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "forma-preflight-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let ws = Self(root);
        ws.write(".forma.md", "---\nschemaVersion: 1\nworkspace: {name: Example, timezone: UTC, canonicalLanguage: en, supportedLanguages: [en]}\nimports: ['control/*.md']\n---\n");
        ws.write("control/topics.md", "---\nschemaVersion: 1\nkind: taxonomy\nid: topics\nprojection: contentGroups\ntitle: Topics\n---\n");
        ws.group("", "");
        ws
    }
    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fn group(&self, schema: &str, create: &str) {
        self.write("control/notes.md",&format!("---\nschemaVersion: 1\nkind: term\ntaxonomy: topics\nid: notes\ntitle: Notes\ninclude: ['local/**/*.md']\n{schema}\n{create}\n---\n"));
    }
    fn view(&self, definition: &str, body: &str) {
        self.write(
            "control/board.md",
            &format!(
                "---\nschemaVersion: 1\nkind: view\ntitle: Board\n{definition}\n---\n{body}\n"
            ),
        );
    }
    fn diagnostics(&self) -> Vec<Diagnostic> {
        check_workspace(&self.0).diagnostics
    }
    fn clean(&self) {
        let check = check_workspace(&self.0);
        assert_eq!(
            check.status,
            OperationStatus::Passed,
            "{:?}",
            check.diagnostics
        );
        assert!(check.diagnostics.is_empty(), "{:?}", check.diagnostics);
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn check_resolves_effective_runtime_config_without_invoking_providers() {
    let ws = Workspace::new();
    ws.write("control/settings.md","---\nworkspace: {timezone: Mars/Base}\nruntime:\n  values:\n    who: {kind: gitConfig, key: missing.key, required: true}\n    clock: {kind: currentDateTime}\n---\n");
    let diagnostics = ws.diagnostics();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].code, "config.timezoneInvalid");
    assert_eq!(diagnostics[0].path.as_deref(), Some("control/settings.md"));
    assert!(load_workspace(&ws.0).unwrap().diagnostics.is_empty());
    ws.write("control/settings.md","---\nworkspace: {timezone: Europe/Paris}\nruntime:\n  values:\n    who: {kind: gitConfig, key: missing.key, required: true}\n---\n");
    ws.clean();
}

#[test]
fn runtime_declarations_check_known_keys_and_allow_extra_metadata() {
    let ws = Workspace::new();
    for (declaration, code) in [
        ("gitConfig, key: ''", "config.runtimeKeyInvalid"),
        ("currentDate, transform: slugify", "transform.failed"),
        ("const, value: x, transform: unknown", "transform.failed"),
    ] {
        ws.write(
            "control/settings.md",
            &format!("---\nruntime:\n  values:\n    clock: {{kind: {declaration}}}\n---\n"),
        );
        let diagnostics = ws.diagnostics();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].code, code);
        assert_eq!(diagnostics[0].path.as_deref(), Some("control/settings.md"));
    }
    ws.write(
        "control/settings.md",
        "---\nruntime:\n  values:\n    clock: {kind: currentDate, description: Calendar}\n---\n",
    );
    ws.view("mode: list\nquery: {description: Empty}", "");
    ws.clean();
}

#[test]
fn runtime_kind_override_distinguishes_inherited_and_explicit_transforms() {
    let ws = Workspace::new();
    ws.write(".forma.md", "---\nschemaVersion: 1\nworkspace: {name: Example, timezone: UTC, canonicalLanguage: en}\nimports: ['control/*.md']\nruntime:\n  values:\n    owner: {kind: const, value: Alice, transform: slugify}\n---\n");
    let overlay = |file: &str, body: &str| {
        ws.write(
            file,
            &format!("---\nruntime:\n  values:\n    owner: {{{body}}}\n---\n"),
        );
    };
    for kind in ["currentDate", "workspaceRoot"] {
        overlay("control/a.md", &format!("kind: {kind}"));
        ws.clean();
    }
    overlay("control/b.md", "transform: slugify");
    let diagnostics = ws.diagnostics();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, "transform.failed");
    assert_eq!(diagnostics[0].path.as_deref(), Some("control/b.md"));
    overlay("control/b.md", "transform: null");
    ws.clean();
    overlay(
        "control/a.md",
        "kind: gitConfig, key: user.name, transform: slugify",
    );
    overlay("control/b.md", "kind: currentDateTime");
    ws.clean();
}

#[test]
fn initial_provider_fragments_validate_transforms_in_either_order() {
    let ws = Workspace::new();
    for (first, second, blamed) in [
        ("kind: currentDate", "transform: slugify", "control/b.md"),
        ("transform: slugify", "kind: currentDate", "control/a.md"),
    ] {
        for (file, body) in [("control/a.md", first), ("control/b.md", second)] {
            ws.write(
                file,
                &format!("---\nruntime:\n  values:\n    clock: {{{body}}}\n---\n"),
            );
        }
        let diagnostics = ws.diagnostics();
        assert_eq!(diagnostics.len(), 1, "{first} {diagnostics:?}");
        assert_eq!(diagnostics[0].code, "transform.failed");
        assert_eq!(diagnostics[0].path.as_deref(), Some(blamed));
    }
}

#[test]
fn create_paths_check_literal_and_provable_segments_without_echoing_defaults() {
    let ws = Workspace::new();
    ws.write("blueprints/custom.md", "# Sample\n");
    for filename in [
        "../bad.md",
        r"folder\bad.md",
        "{{ input.slug }}/../bad.md",
        "{{ input.fixed }}",
    ] {
        ws.group("",&format!("create:\n  directory: local\n  filename: '{filename}'\n  template: blueprints/custom.md\n  inputs:\n    slug: {{required: true}}\n    fixed: {{default: '../private-value.md'}}"));
        let diagnostics = ws.diagnostics();
        assert_eq!(diagnostics.len(), 1, "{filename}: {diagnostics:?}");
        assert_eq!(diagnostics[0].code, "path.invalid");
        assert_eq!(diagnostics[0].path.as_deref(), Some("control/notes.md"));
        assert!(!format!("{diagnostics:?}").contains("private-value"));
    }
    ws.group("","create:\n  directory: local\n  filename: '{{ input.slug }}.md'\n  template: blueprints/custom.md\n  inputs:\n    slug: {required: true}");
    ws.clean();
}

fn expect_warning(ws: &Workspace, code: &str) {
    let result = check_workspace(&ws.0);
    assert_eq!(result.status, OperationStatus::Warning, "{result:?}");
    assert_eq!(result.diagnostics.len(), 1, "{result:?}");
    assert_eq!(result.diagnostics[0].code, code);
    assert!(discover_workspace(&ws.0).unwrap().diagnostics.is_empty());
}

#[test]
fn only_proven_target_mismatches_warn() {
    let ws = Workspace::new();
    ws.write("blueprints/custom.md", "# Sample\n");
    let target = |directory: &str, filename: &str| {
        ws.group("",&format!("create:\n  directory: '{directory}'\n  filename: '{filename}'\n  template: blueprints/custom.md\n  inputs:\n    slug: {{required: true}}"))
    };
    for (directory, filename) in [
        ("local", "note.txt"),
        ("local", "{{ input.slug }}.txt"),
        ("other", "{{ input.slug }}.md"),
        ("local", ".index.md"),
    ] {
        target(directory, filename);
        expect_warning(&ws, "create.targetOutsideGroup");
    }
    for (directory, filename) in [
        ("local", "folders/note.md"),
        ("local", "{{ input.slug }}"),
        ("{{ input.slug }}", "page.md"),
        ("local/{{ input.slug }}", "page.md"),
    ] {
        target(directory, filename);
        ws.clean();
    }
}

#[test]
fn derived_target_paths_keep_known_fragments_without_expanding_transforms() {
    let ws = Workspace::new();
    ws.write("blueprints/custom.md", "# Sample\n");
    for (dir, file) in [
        ("local", "{{ input.alias }}.md"),
        ("local", "{{ input.indirect }}.md"),
        ("local/{{ input.indirect }}", "page.md"),
    ] {
        ws.group(
            "",
            &format!(
                "create:
  directory: '{dir}'
  filename: '{file}'
  template: blueprints/custom.md
  inputs:
    title: {{required: true}}
    alias: {{default: '../private-name-{{{{ input.title }}}}'}}
    indirect: {{default: '{{{{ input.alias }}}}'}}"
            ),
        );
        let diagnostics = ws.diagnostics();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].code, "path.invalid");
        assert!(!format!("{diagnostics:?}").contains("private-name"));
    }
    ws.group(
        "",
        "create:
  directory: local
  filename: '{{ input.alias }}.md'
  template: blueprints/custom.md
  inputs:
    title: {required: true}
    alias: {default: '../{{ input.title }}', transform: slugify}",
    );
    ws.clean();
}

#[test]
fn target_checks_use_language_classification_and_proven_glob_constraints() {
    let ws = Workspace::new();
    ws.write("blueprints/custom.md", "# Sample\n");
    ws.write(".forma.md", "---\nschemaVersion: 1\nworkspace: {name: Example, timezone: UTC, canonicalLanguage: en, supportedLanguages: [en, zh-Hans]}\nimports: ['control/*.md', 'local/*.conf.md']\n---\n");
    ws.write("local/existing.md", "# Existing\n");
    ws.write("control/subset.md", "---\nschemaVersion: 1\nkind: term\ntaxonomy: topics\ninclude: ['local/subset/**/*.md']\n---\n");
    let target = |pattern: &str, dir: &str, file: &str| {
        ws.write(
            "control/notes.md",
            &format!(
                "---
schemaVersion: 1
kind: term
taxonomy: topics
include: ['{pattern}']
create:
  directory: '{dir}'
  filename: '{file}'
  template: blueprints/custom.md
  inputs:
    raw: {{required: true}}
    slug: {{default: '{{{{ input.raw }}}}', transform: slugify}}
    alias: {{default: '{{{{ input.slug }}}}'}}
    indirect: {{default: '{{{{ input.alias }}}}'}}
---\n"
            ),
        );
    };
    for (pattern, dir, file) in [
        ("local/**/*.md", "local/{{ input.slug }}", ".index.md"),
        ("local/**/*.md", "local/{{ input.raw }}", ".forma.md"),
        ("local/**/*.md", "local/subset", "{{ input.slug }}.md"),
        ("local/**/*.md", "local", "{{ input.indirect }}.en.md"),
        (
            "local/**/*.md",
            "local/{{ input.raw }}",
            "{{ input.slug }}.en.md",
        ),
        ("local/**/*.md", "local", "{{ input.indirect }}.conf.md"),
        ("local/**/*.md", "local", "existing.en.md"),
        ("local/**/*.md", "local", "new.zh-hans.md"),
        ("local/**/*.md", "local", "{{ input.slug }}.en.md"),
        ("local/**/*.md", "local/{{ input.raw }}", "new.en.md"),
        ("local/*.md", "local/extra", "{{ input.raw }}.md"),
        ("local/**/*.md", "local", "{{ input.raw }}.mdx"),
        ("local/**/*.mdx", "local", "{{ input.slug }}.md"),
        ("local/**/*.md", "local", "{{ input.slug }}.conf.md"),
    ] {
        target(pattern, dir, file);
        expect_warning(&ws, "create.targetOutsideGroup");
    }
    for (pattern, dir, file) in [
        ("local/**/*.md", "local", "new.fr.md"),
        (
            "local/**/*.md",
            "local/{{ input.raw }}",
            "{{ input.raw }}.en.md",
        ),
        ("local/**/*.md", "local", "{{ input.slug }}.index.md"),
        ("local/**/*.md", "local", "{{ input.slug }}.forma.md"),
        ("local/**/*.md", "local/subset-other", "{{ input.slug }}.md"),
        ("local/**/*.mdx", "local", "new.en.mdx"),
        ("local/**/*.{md,mdx}", "local", "{{ input.raw }}.mdx"),
        ("local/**/*.md", "local", "{{ input.raw }}.conf.md"),
        ("local/*/*.md", "local", "{{ input.raw }}.md"),
        ("local/**/*.md", "local/extra", "{{ input.slug }}.conf.md"),
    ] {
        target(pattern, dir, file);
        ws.clean();
    }
}

#[test]
fn references_use_the_real_index_and_skip_unknown_inputs() {
    let ws = Workspace::new();
    ws.write("control/types.md","---\nschemaVersion: 1\nkind: types\ntypes:\n  related: {kind: entryRef, source: control/notes, input: {transform: slugify}}\n---\n");
    ws.group("schema:\n  type: object\n  fields:\n    links: {type: list, items: {type: related}}\n    parent: {type: entryRef}", "create:\n  directory: local\n  filename: 'child.md'\n  template: blueprints/custom.md\n  inputs:\n    dynamic: {required: true}\n    fixed: {default: private-missing}");
    ws.write("local/first-note.md", "# First\n");
    ws.write(
        "blueprints/custom.md",
        "---\nlinks: ['First Note', '{{ input.dynamic }}']\nparent: local/first-note.md\n---\n",
    );
    ws.clean();
    ws.write(
        "blueprints/custom.md",
        "---\nlinks: ['First Note', '{{ input.fixed }}']\n---\n",
    );
    expect_warning(&ws, "template.entryRefUnresolved");
    assert!(!format!("{:?}", ws.diagnostics()).contains("private-missing"));
    ws.write(
        "blueprints/custom.md",
        "---\nparent: local/missing.md\n---\n",
    );
    expect_warning(&ws, "template.entryRefUnresolved");
    ws.write("local/missing.md", "# New page\n");
    ws.clean();
}

#[test]
fn impossible_dates_are_check_only_and_only_for_date_schemas() {
    let ws = Workspace::new();
    ws.group("schema:\n  type: object\n  fields:\n    dates: {type: list, items: {type: date}}\n    label: {type: string}","create:\n  directory: local\n  filename: next.md\n  template: blueprints/custom.md");
    ws.write("blueprints/custom.md", "---\ndates: ['2028-02-29']\n---\n");
    ws.write(
        "local/a.md",
        "---\ndates: ['2026-02-29']\nlabel: '2026-02-31'\n---\n",
    );
    expect_warning(&ws, "schema.dateImpossible");
    ws.write(
        "local/a.md",
        "---\ndates: ['2028-02-29']\nlabel: '2026-02-31'\n---\n",
    );
    ws.clean();
    ws.write("blueprints/custom.md", "---\ndates: ['2028-02-30']\n---\n");
    expect_warning(&ws, "schema.dateImpossible");
}

#[test]
fn check_only_warns_for_explicit_unsupported_config_versions() {
    let ws = Workspace::new();
    ws.write("local/a.md", "---\nschemaVersion: 98\n---\n");
    ws.write("control/v.md", "---\nkind: view\nmode: list\n---\n");
    ws.clean();
    ws.write(
        "control/v.md",
        "---\nschemaVersion: 99\nkind: view\nmode: list\n---\n",
    );
    expect_warning(&ws, "config.schemaVersionUnsupported");
    ws.write(
        "control/v.md",
        "---\nschemaVersion: 1\nkind: view\nmode: list\n---\n",
    );
    ws.write("control/settings.md", "---\nschemaVersion: 99\n---\n");
    expect_warning(&ws, "config.schemaVersionUnsupported");
    assert_eq!(
        ws.diagnostics()[0].path.as_deref(),
        Some("control/settings.md")
    );
}
