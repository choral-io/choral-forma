use forma_core::{
    Diagnostic, DiagnosticLocation, DiagnosticSeverity, OperationStatus, check_workspace,
    create_entry, create_preview, discover_workspace, load_workspace,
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
fn configured_views_are_checked_without_rendering_or_changing_discovery() {
    let ws = Workspace::new();
    ws.write(
        ".forma/views/ignored.md",
        "---\nkind: view\nmode: typo\n---\n",
    );
    ws.view(
        "mode: list\nsource: {type: pages, include: ['missing/**/*.md']}",
        "",
    );
    ws.clean();
    for (definition, body, code) in [
        ("mode: llist", "", "view.modeInvalid"),
        (
            "mode: list\nquery: {field: fields.label, op: exists}",
            "",
            "view.queryInvalid",
        ),
        (
            "mode: list\nquery: {all: [{op: exists, field: fields.label, any: [{op: exists, field: entry.title}]}]}",
            "",
            "view.queryInvalid",
        ),
        (
            "mode: list\nsource: {type: pages, include: ['local/[']}",
            "",
            "view.sourceInvalid",
        ),
        (
            "mode: list\nquery: {all: [{field: fields.label, op: equels, value: a}]}",
            "",
            "view.invalid",
        ),
        (
            "mode: list\nquery: {all: [{field: fields.label, op: exists, value: a}]}",
            "",
            "view.queryInvalid",
        ),
        (
            "mode: list\nquery: {all: [{field: fields.label, op: in, value: a}]}",
            "",
            "view.queryInvalid",
        ),
        (
            "mode: list\nquery: {any: [{field: fields.label, op: contains}]}",
            "",
            "view.queryInvalid",
        ),
        (
            "mode: kanban\nkanban:\n  columns:\n    - id: recent\n      label: Recent\n      query: {not: [{field: fields., op: exists}]}",
            "",
            "view.queryInvalid",
        ),
        ("mode: kanban", "", "view.invalid"),
        ("mode: calendar", "", "view.calendarBindingInvalid"),
        ("mode: gantt", "", "view.ganttBindingInvalid"),
        (
            "mode: graph\ngraph: {presentation: {nodes: {colorBy: {taxonomy: typo}}}}",
            "",
            "view.graphTaxonomyMissing",
        ),
        (
            "mode: list",
            "<!-- forma:content -->\n<!-- forma:content -->",
            "view.mountMultiple",
        ),
        ("mode: list", "<!-- forma-view -->", "view.mountMissing"),
    ] {
        ws.view(definition, body);
        let diagnostics = ws.diagnostics();
        assert!(
            diagnostics.iter().any(|d| d.code == code
                && d.path.as_deref() == Some("control/board.md")
                && d.severity == DiagnosticSeverity::Error),
            "{definition} {body}: {diagnostics:?}"
        );
        assert!(discover_workspace(&ws.0).unwrap().diagnostics.is_empty());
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
fn creation_preserves_frontmatter_line_endings_and_literal_body_input() {
    for newline in ["\r\n", "\n"] {
        let ws = Workspace::new();
        ws.group(
            "schema: {type: object, fields: {count: {type: integer}, title: {type: string}}}",
            "create:
  directory: local
  filename: sample.md
  template: blueprints/sample.md
  inputs:
    count: {default: 42}
    title: {required: true}",
        );
        let template = "---\ntitle: '{{ input.title }}'\ncount: '{{ input.count }}'\n---\n# {{ input.title }}\nEnd";
        ws.write("blueprints/sample.md", &template.replace('\n', newline));
        ws.clean();

        let title = "First\n---\n第二行";
        let inputs = std::collections::BTreeMap::from([("title".to_owned(), title.into())]);
        let preview = create_preview(&ws.0, "notes", inputs.clone()).unwrap();
        assert_eq!(preview.status, OperationStatus::Passed);
        let content = preview.content;
        let fields = content.frontmatter.unwrap();
        assert_eq!(fields["title"], title);
        assert_eq!(fields["count"], 42);
        assert_eq!(content.body, format!("# {title}{newline}End"));
        let header = content.source.strip_suffix(&content.body).unwrap();
        assert!(header.starts_with(&format!("---{newline}")));
        assert!(header.ends_with(&format!("{newline}---{newline}")));
        assert!(!header.replace(newline, "").contains(['\r', '\n']));

        let created = create_entry(&ws.0, "notes", inputs).unwrap();
        assert_eq!(
            fs::read(ws.0.join(created.created.path)).unwrap(),
            content.source.as_bytes()
        );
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
fn view_filters_and_temporal_bindings_follow_configured_schemas() {
    let ws = Workspace::new();
    ws.group(
        "schema:\n  type: object\n  fields:\n    starts: {type: date}\n    label: {type: string}",
        "",
    );
    for (filter, code) in [
        ("unknown: [notes]", "view.taxonomyMissing"),
        ("topics: [unknown]", "view.termMissing"),
    ] {
        ws.view(
            &format!("mode: list\nsource: {{type: pages, taxonomy: {{{filter}}}}}"),
            "",
        );
        let errors = ws.diagnostics();
        assert!(
            errors
                .iter()
                .any(|d| d.code == code && d.severity == DiagnosticSeverity::Error),
            "{errors:?}"
        );
    }
    ws.view("mode: list\nsource: {type: pages, taxonomy: {topics: []}}\nquery: {all: [{field: fields.open, op: exists, value: false}]}","");
    ws.clean();
    let calendar = |field: &str| {
        ws.view(&format!("mode: calendar\nsource: {{type: pages, taxonomy: {{topics: [notes]}}}}\ncalendar:\n  start: {{field: fields.{field}}}"),"")
    };
    calendar("missing");
    expect_warning(&ws, "view.bindingSchemaInvalid");
    calendar("label");
    expect_warning(&ws, "view.bindingSchemaInvalid");
    calendar("starts");
    ws.clean();
    ws.view("mode: gantt\nsource: {type: pages, taxonomy: {topics: [notes]}}\ngantt:\n  start: {field: fields.starts}\n  progress: {field: fields.label}","");
    expect_warning(&ws, "view.bindingSchemaInvalid");
}

#[test]
fn invalid_gantt_start_does_not_hide_independent_binding_warnings() {
    let ws = Workspace::new();
    ws.group(
        "schema:
  type: object
  fields:
    label: {type: string}
    due: {type: date}
    opened: {type: datetime}",
        "",
    );
    let check = |bindings: &str, expected: &[&str]| {
        ws.view(&format!("mode: gantt\ngantt:\n{bindings}"), "");
        let result = check_workspace(&ws.0);
        assert_eq!(result.status, OperationStatus::Warning, "{result:?}");
        assert_eq!(result.diagnostics.len(), expected.len(), "{result:?}");
        for name in expected {
            let location = DiagnosticLocation::Frontmatter {
                field: format!("gantt.{name}.field"),
                index: None,
            };
            assert!(
                result.diagnostics.iter().any(|d| {
                    d.code == "view.bindingSchemaInvalid" && d.location.as_ref() == Some(&location)
                }),
                "{name}: {result:?}"
            );
        }
    };
    let bindings = "  start: {field: fields.missing}
  end: {field: fields.due}
  progress: {field: fields.label}
  milestone: {field: fields.label}
  dependencies: {field: fields.label}";
    let warnings = ["start", "progress", "milestone", "dependencies"];
    check(bindings, &warnings);
    ws.write("local/a.md", "---\ndue: 2026-09-01\nlabel: Example\n---\n");
    check(bindings, &warnings);
    check(
        "  start: {field: fields.label}\n  end: {field: fields.missing}",
        &["start", "end"],
    );
    check(
        "  start: {field: fields.opened}\n  end: {field: fields.due}",
        &["end"],
    );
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

#[test]
fn source_paths_and_misplaced_queries_are_check_only() {
    let ws = Workspace::new();
    let error = |definition: &str, code: &str| {
        ws.view(definition, "");
        let diagnostics = ws.diagnostics();
        assert_eq!(diagnostics.len(), 1, "{definition} {diagnostics:?}");
        assert_eq!(diagnostics[0].code, code);
        assert_eq!(diagnostics[0].severity, DiagnosticSeverity::Error);
        assert!(discover_workspace(&ws.0).unwrap().diagnostics.is_empty());
    };
    for field in ["include", "exclude"] {
        for pattern in [
            "../local/**/*.md",
            "/local/*.md",
            r"local\*.md",
            "C:/local/*.md",
            "~/local/*.md",
        ] {
            error(
                &format!("mode: list\nsource: {{type: pages, {field}: ['{pattern}']}}"),
                "view.sourceInvalid",
            );
        }
    }
    error(
        "mode: list\nquery: {source: {type: pages, taxonomy: {topics: [notes]}}}",
        "view.queryInvalid",
    );
    error(
        "mode: kanban\nkanban:\n  columns:\n    - {id: all, label: All, query: {source: {type: pages}}}",
        "view.queryInvalid",
    );
    ws.view("mode: list\nsource: {type: pages, include: ['unknown/**/*.{md,mdx}']}\nquery: {description: Empty}", "");
    ws.clean();
}

#[test]
fn nested_query_sources_are_reported_without_inspecting_predicate_values() {
    let ws = Workspace::new();
    let query = "all: [{field: fields.state, op: exists}, {any: [{not: [{field: fields.hidden, op: exists, source: {type: pages, include: ['archive/**']}}]}]}]";
    for (definition, prefix) in [
        (format!("mode: list\nquery: {{{query}}}"), "query"),
        (
            format!(
                "mode: kanban\nkanban:\n  columns:\n    - id: first\n      label: First\n    - id: next\n      label: Next\n      query: {{{query}}}"
            ),
            "kanban.columns[1].query",
        ),
    ] {
        ws.view(&definition, "");
        let check = check_workspace(&ws.0);
        assert_eq!(check.status, OperationStatus::Failed, "{check:?}");
        assert_eq!(check.diagnostics.len(), 1);
        let error = &check.diagnostics[0];
        assert_eq!(error.code, "view.queryInvalid");
        assert_eq!(error.path.as_deref(), Some("control/board.md"));
        assert_eq!(
            error.location,
            Some(DiagnosticLocation::Frontmatter {
                field: format!("{prefix}.all[1].any[0].not[0].source"),
                index: None,
            })
        );
        assert!(discover_workspace(&ws.0).unwrap().diagnostics.is_empty());
    }
    ws.view(
        "mode: list
source: {type: pages, include: ['archive/**']}
query:
  all:
    - field: fields.source
      op: equals
      value: {source: data, any: [{source: nested}]}",
        "",
    );
    ws.clean();
}

#[test]
fn binding_checks_keep_only_possible_content_groups() {
    let ws = Workspace::new();
    ws.group(
        "schema:\n  type: object\n  fields:\n    opens: {type: string}",
        "",
    );
    ws.write(
        "control/extra.md",
        "---
schemaVersion: 1
kind: term
taxonomy: topics
include: ['extra/**/*.md', 'more/*.md']
schema:
  type: object
  fields:
    opens: {type: date}
    parent: {type: entryRef}
---\n",
    );
    for mode in [
        "mode: calendar\ncalendar: {start: {field: fields.opens}}",
        "mode: gantt\ngantt: {start: {field: fields.opens}}",
        "mode: graph\ngraph: {edges: [{source: fields, field: parent}]}",
    ] {
        for filter in [
            "source: {type: pages, include: ['local/**/*.md']}",
            "source: {type: pages, exclude: ['extra/**/*.md', 'more/**']}",
            "source: {type: pages, include: ['local/**/*.md', 'extra/*.md'], exclude: ['extra/**']}",
            "query: {all: [{field: entry.space, op: equals, value: notes}]}",
        ] {
            ws.view(&format!("{mode}\n{filter}"), "");
            expect_warning(&ws, "view.bindingSchemaInvalid");
        }
        for filter in [
            "source: {type: pages, include: ['**/*.md']}",
            "source: {type: pages, include: ['{local,extra}/**/*.md']}",
            "source: {type: pages, exclude: ['extra/**/*.md']}",
            "source: {type: pages, include: ['unknown/**/*.md']}",
            "source: {type: pages, exclude: ['extra/*.md', 'more/*.md']}",
            "query: {any: [{field: entry.space, op: equals, value: notes}, {field: fields.open, op: exists}]}",
        ] {
            ws.view(&format!("{mode}\n{filter}"), "");
            ws.clean();
        }
    }
}

#[test]
fn binding_checks_warn_about_unreadable_targets_but_allow_open_frontmatter() {
    let ws = Workspace::new();
    ws.group(
        "schema:\n  type: object\n  fields:\n    parent: {type: entryRef}",
        "",
    );
    for definition in [
        "mode: table\ntable: {columns: [field.title]}",
        "mode: table\ntable: {columns: [{field: entry.titel, label: Title}]}",
        "mode: list\nsort: [{field: entry.titel}]",
        "mode: list\nsort: [{field: source.path}]",
        "mode: kanban\nkanban: {columns: [{id: all, label: All, sort: [{field: fields..label}]}]}",
        "mode: graph\ngraph: {edges: [{source: fields, field: parent, intent: link}]}",
        "mode: graph\ngraph: {edges: [{source: fields, field: parent, intent: embed}]}",
        "mode: graph\ngraph: {edges: [{source: body, intent: reference}]}",
    ] {
        ws.view(definition, "");
        expect_warning(&ws, "view.bindingTargetInvalid");
        assert!(ws.diagnostics()[0].location.is_some());
    }
    for definition in [
        "mode: table\ntable: {columns: [fields.extra.label, entry.title, entry.kind, entry.space, entry.path]}\nsort: [{field: fields.undeclared}]",
        "mode: graph\ngraph: {edges: [{source: fields, field: parent, intent: reference}, {source: body, intent: link}, {source: body, intent: embed}]}",
    ] {
        ws.view(definition, "");
        ws.clean();
    }
}

#[test]
fn cross_group_views_only_need_one_applicable_schema() {
    let ws = Workspace::new();
    ws.write(
        "control/extra.md",
        "---
schemaVersion: 1
kind: term
taxonomy: topics
id: extra
include: ['extra/**/*.md']
schema:
  type: object
  fields:
    opens: {type: date}
    closes: {type: datetime}
    links: {type: list, items: {type: entryRef}}
---
",
    );
    ws.view(
        "mode: graph
graph: {edges: [{source: fields, field: links}]}",
        "",
    );
    ws.clean();
    ws.view(
        "mode: graph
source: {type: pages, taxonomy: {topics: [notes]}}
graph: {edges: [{source: fields, field: links}]}",
        "",
    );
    expect_warning(&ws, "view.bindingSchemaInvalid");
    ws.view(
        "mode: graph
graph: {edges: [{source: fields}]}",
        "",
    );
    assert!(
        ws.diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.code == "view.graphEdgeInvalid")
    );
    ws.view(
        "mode: calendar
calendar: {start: {field: fields.opens}}",
        "",
    );
    ws.clean();
    ws.view(
        "mode: calendar
calendar: {start: {field: fields.opens}, end: {field: fields.closes}}",
        "",
    );
    expect_warning(&ws, "view.bindingSchemaInvalid");
}
