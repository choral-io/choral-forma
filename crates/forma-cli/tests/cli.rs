use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{hash::Hash, hash::Hasher};

use forma_core::FORMA_CONFIG_PATH;
use serde_json::Value;

#[cfg(unix)]
use std::process::Stdio;

fn copy_starter_workspace(root: &Path) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("examples/getting-started-workspace");
    copy_dir_recursive(&source, root);
    remove_guideline_references(root);
    clear_starter_content(root);
}

fn copy_dir_recursive(source: &Path, target: &Path) {
    std::fs::create_dir_all(target).unwrap();
    for entry in std::fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let source_path = entry.path();
        let target_path = target.join(entry.file_name());
        if source_path.is_dir() {
            copy_dir_recursive(&source_path, &target_path);
        } else {
            std::fs::copy(&source_path, &target_path).unwrap();
        }
    }
}

fn clear_starter_content(root: &Path) {
    for directory in ["notes", "tasks", "members", "guidelines"] {
        let path = root.join(directory);
        if path.exists() {
            std::fs::remove_dir_all(&path).unwrap();
        }
        std::fs::create_dir_all(path).unwrap();
    }
}

fn remove_guideline_references(root: &Path) {
    let config_path = root.join(FORMA_CONFIG_PATH);
    let config = std::fs::read_to_string(&config_path)
        .unwrap()
        .replace("\r\n", "\n");
    std::fs::write(
        &config_path,
        config.replace(
            "\nguidelines:\n  - \"guidelines/workspace-operations.md\"\n  - \"guidelines/task-selection.md\"\n",
            "\n",
        ),
    )
    .unwrap();

    let tasks_path = root.join(".forma/spaces/tasks.md");
    let tasks = std::fs::read_to_string(&tasks_path)
        .unwrap()
        .replace("\r\n", "\n");
    std::fs::write(
        &tasks_path,
        tasks.replace(
            "guidelines:\n  - \"guidelines/workspace-operations.md\"\n",
            "",
        ),
    )
    .unwrap();
}

fn write_config(root: &Path, yaml: &str) {
    std::fs::write(
        root.join(FORMA_CONFIG_PATH),
        format!("---\n{}---\n\n# Forma Workspace\n", yaml),
    )
    .unwrap();
}

#[test]
fn starter_fixture_removes_guideline_references_from_crlf_files() {
    let root = fixture_root("starter-guidelines-crlf");
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("examples/getting-started-workspace");
    copy_dir_recursive(&source, &root);
    for path in [FORMA_CONFIG_PATH, ".forma/spaces/tasks.md"] {
        let file = root.join(path);
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, text.replace("\r\n", "\n").replace('\n', "\r\n")).unwrap();
    }

    remove_guideline_references(&root);
    clear_starter_content(&root);
    let check = forma(&root).args(["check", "--json"]).output().unwrap();
    std::fs::remove_dir_all(root).unwrap();

    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );
}

#[test]
fn prints_placeholder_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_forma"))
        .output()
        .expect("forma binary should run");

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("forma {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn supports_standard_version_flag() {
    let output = Command::new(env!("CARGO_BIN_EXE_forma"))
        .arg("--version")
        .output()
        .expect("forma --version should run");

    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("forma {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert!(output.stderr.is_empty());
}

#[cfg(unix)]
#[test]
fn exits_quietly_when_json_or_markdown_stdout_pipe_is_closed() {
    for arguments in [
        vec!["docs", "get", "cli.skills", "--json"],
        vec!["docs", "get", "cli.skills"],
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_forma"))
            .args(arguments)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("forma should start");
        drop(child.stdout.take());

        let output = child
            .wait_with_output()
            .expect("forma should exit after stdout closes");
        assert!(
            output.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            !String::from_utf8_lossy(&output.stderr).contains("panicked"),
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn help_exposes_generic_commands_without_task_specific_helpers() {
    let output = Command::new(env!("CARGO_BIN_EXE_forma"))
        .arg("--help")
        .output()
        .expect("forma --help should run");

    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("view"));
    assert!(stdout.contains("list"));
    assert!(stdout.contains("inspect"));
    assert!(stdout.contains("reference"));
    assert!(stdout.contains("site"));
    assert!(!stdout.contains("tasks"));
    assert!(!stdout.contains("board"));
}

#[test]
fn site_build_help_has_no_configurable_home_entry() {
    let output = Command::new(env!("CARGO_BIN_EXE_forma"))
        .args(["site", "build", "--help"])
        .output()
        .expect("forma site build --help should run");

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.contains("--home"));
}

#[test]
fn self_update_help_exposes_only_release_scoped_controls() {
    let output = Command::new(env!("CARGO_BIN_EXE_forma"))
        .args(["self-update", "--help"])
        .output()
        .expect("forma self-update --help should run");

    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8_lossy(&output.stdout);
    for option in [
        "[VERSION]",
        "--check",
        "--yes",
        "--reinstall",
        "--allow-downgrade",
        "--json",
    ] {
        assert!(stdout.contains(option), "missing {option} in {stdout}");
    }
    for unsupported in ["--url", "--asset", "--channel", "--branch"] {
        assert!(!stdout.contains(unsupported));
    }
}

#[test]
fn self_update_reinstall_requires_an_exact_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_forma"))
        .args(["self-update", "--reinstall"])
        .output()
        .expect("forma self-update should reject an unscoped reinstall");

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--reinstall"));
    assert!(String::from_utf8_lossy(&output.stderr).contains("<VERSION>"));
}

#[test]
fn self_update_json_failure_is_machine_readable_without_a_workspace() {
    let root = fixture_root("self-update-json-error");
    std::fs::create_dir_all(&root).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_forma"))
        .current_dir(&root)
        .args(["self-update", "not-a-version", "--json"])
        .output()
        .expect("forma self-update should report invalid versions");

    assert!(!output.status.success());
    assert!(output.stderr.is_empty());
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["schemaVersion"], 1);
    assert_eq!(result["operation"], "self.update");
    assert_eq!(result["status"], "failed");
    assert_eq!(result["diagnostics"][0]["code"], "self.updateFailed");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn site_build_writes_deterministic_static_data_without_mutating_sources() {
    let root = fixture_root("site-build-artifact");
    std::fs::create_dir_all(&root).unwrap();
    copy_starter_workspace(&root);
    let entry = root.join("notes/static-site.md");
    let source = "---\nkind: note\ntitle: Static Site\nsummary: Static artifact fixture.\n---\n\n# Static Site\n\nThe neutral homepage body is present.\n\n## Details\n\n![Diagram](../assets/diagram.svg)\n![Spaced Resource](<../assets/diagram space.svg>)\n![Unicode Resource](../assets/图.svg)\n![Percent Resource](../assets/100%.svg)\n\n[Spaced Page](<with space.md>)\n[Unicode Page](你好.md)\n[Percent Page](100%.md)\n\n## Root\n\n[Root title link](#Root)\n\n## Entry top\n\n[Entry top title link](#Entry%20top)\n";
    std::fs::write(&entry, source).unwrap();
    let mut workspace_source = std::fs::read_to_string(root.join(".forma.md")).unwrap();
    workspace_source.push_str("\n# Static Workspace Home\n\nThe workspace root body is present.\n\n![Diagram](assets/diagram.svg)\n![Spaced Resource](<assets/diagram space.svg>)\n![Unicode Resource](assets/图.svg)\n![Percent Resource](assets/100%.svg)\n\n[Spaced Page](<notes/with space.md>)\n[Unicode Page](notes/你好.md)\n[Percent Page](notes/100%.md)\n");
    std::fs::write(root.join(".forma.md"), workspace_source).unwrap();
    for (path, title) in [
        ("notes/with space.md", "With Space"),
        ("notes/你好.md", "Unicode"),
        ("notes/100%.md", "Literal Percent"),
    ] {
        std::fs::write(
            root.join(path),
            format!("---\nkind: note\ntitle: {title}\nsummary: {title} route fixture.\n---\n\n# {title}\n"),
        )
        .unwrap();
    }
    std::fs::create_dir_all(root.join("notes/a")).unwrap();
    for (path, title) in [
        ("notes/a--b.md", "Flat identity"),
        ("notes/a/b.md", "Nested identity"),
    ] {
        std::fs::write(root.join(path), format!("# {title}\n")).unwrap();
    }
    std::fs::write(
        root.join("notes/static-site.zh-hans.md"),
        "---\nkind: note\ntitle: 静态站点\nsummary: 本地化静态页面。\n---\n\n# 静态站点\n\n本地化正文。\n",
    )
    .unwrap();
    std::fs::write(
        root.join("assets/diagram.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\"><title>Fixture diagram</title></svg>",
    )
    .unwrap();
    for path in [
        "assets/diagram space.svg",
        "assets/图.svg",
        "assets/100%.svg",
    ] {
        std::fs::write(
            root.join(path),
            format!("<svg xmlns=\"http://www.w3.org/2000/svg\"><title>{path}</title></svg>"),
        )
        .unwrap();
    }
    std::fs::write(root.join("assets/decoy.svg"), "<svg/>").unwrap();
    let view = root.join(".forma/views/notes.md");
    let mut view_source = std::fs::read_to_string(&view).unwrap();
    view_source.push_str("\n\n## After the projection\n");
    std::fs::write(view, view_source).unwrap();

    let output = forma(&root)
        .args([
            "site",
            "build",
            "--out",
            "dist/site",
            "--base-url",
            "https://example.test",
            "--root-path",
            "/preview",
            "--json",
        ])
        .output()
        .expect("forma site build should run");
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["operation"], "site.build");
    assert_eq!(result["status"], "passed");
    assert!(result["counts"]["pages"].as_u64().unwrap() > 10);
    assert_eq!(result["counts"]["copiedResources"], 5);
    assert!(root.join("dist/site/index.html").is_file());
    assert!(
        root.join("dist/site/notes/static-site.md/index.html")
            .is_file()
    );
    assert!(
        root.join("dist/site/notes/static-site.zh-hans.md/index.html")
            .is_file()
    );
    assert!(root.join("dist/site/-/views/index.html").is_file());
    assert!(root.join("dist/site/-/views/notes/index.html").is_file());
    assert!(root.join("dist/site/~/index.html").is_file());
    assert!(root.join("dist/site/~/spaces/notes/index.html").is_file());
    assert!(root.join("dist/site/404.html").is_file());
    assert!(root.join("dist/site/sitemap.xml").is_file());
    assert!(root.join("dist/site/robots.txt").is_file());
    assert!(root.join("dist/site/_headers").is_file());
    // Everything the artifact adds is under `-/`, except the files hosts look for at its root.
    for item in std::fs::read_dir(root.join("dist/site")).unwrap() {
        let item = item.unwrap();
        let name = item.file_name().to_string_lossy().to_string();
        if item.file_type().unwrap().is_file() {
            assert!(
                forma_core::routes::STATIC_SITE_ROOT_FILES.contains(&name.as_str()),
                "unexpected root file {name}"
            );
        } else {
            assert!(
                name == "-" || name == "~" || name == "notes",
                "unexpected root directory {name}"
            );
        }
    }
    assert!(root.join("dist/site/-/raw/assets/diagram.svg").is_file());
    assert!(
        root.join("dist/site/-/raw/assets/diagram space.svg")
            .is_file()
    );
    assert!(root.join("dist/site/-/raw/assets/图.svg").is_file());
    assert!(root.join("dist/site/-/raw/assets/100%.svg").is_file());
    for path in [
        "assets/diagram space.svg",
        "assets/图.svg",
        "assets/100%.svg",
    ] {
        assert_eq!(
            std::fs::read(root.join(path)).unwrap(),
            std::fs::read(root.join("dist/site/-/raw").join(path)).unwrap(),
            "{path}"
        );
    }
    assert!(
        root.join("dist/site/notes/with space.md/index.html")
            .is_file()
    );
    assert!(root.join("dist/site/notes/你好.md/index.html").is_file());
    assert!(root.join("dist/site/notes/100%.md/index.html").is_file());
    assert!(root.join("dist/site/-/raw/assets/logo.svg").is_file());
    assert!(!root.join("dist/site/-/raw/assets/decoy.svg").exists());
    let artifact_id = result["artifactId"].as_str().unwrap();
    assert_eq!(artifact_id.len(), 64);
    let data_root = root.join("dist/site/-/data").join(artifact_id);
    let dashboard = std::fs::read_to_string(data_root.join("dashboard.json")).unwrap();
    let manifest: Value = serde_json::from_str(&dashboard).unwrap();
    assert_eq!(manifest["schemaVersion"], 4);
    assert_eq!(manifest["artifactId"], artifact_id);
    let entry_detail = manifest["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["path"] == "notes/static-site.md")
        .unwrap();
    let detail: Value = serde_json::from_slice(
        &std::fs::read(data_root.join(entry_detail["dataPath"].as_str().unwrap())).unwrap(),
    )
    .unwrap();
    assert_eq!(detail["artifactId"], artifact_id);
    assert_eq!(detail["routePath"], "/notes/static-site.md");
    let mut exact_references = manifest["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| {
            matches!(
                entry["path"].as_str(),
                Some("notes/a--b.md" | "notes/a/b.md")
            )
        });
    let flat = exact_references.next().unwrap();
    let nested = exact_references.next().unwrap();
    assert_ne!(flat["dataPath"], nested["dataPath"]);
    assert_ne!(flat["routePath"], nested["routePath"]);
    assert!(!dashboard.contains(root.to_string_lossy().as_ref()));
    assert!(!dashboard.contains("/rpc"));
    let index = std::fs::read_to_string(root.join("dist/site/index.html")).unwrap();
    assert!(index.contains(r#"<script data-forma-static-workspace type="application/json">"#));
    assert!(!index.contains("window.__FORMA_STATIC_WORKSPACE__"));
    assert!(index.contains(&format!(r#""dataBaseUrl":"/preview/-/data/{artifact_id}""#)));
    assert!(index.contains(r#""dataSchemaVersion":4"#));
    assert!(index.contains(r#""runtimeVersion":1"#));
    assert!(index.contains(r#""baseUrl":"https://example.test""#));
    assert!(index.contains(r#""rootPath":"/preview""#));
    assert!(index.contains("The workspace root body is present."));
    assert!(index.contains(r#"href="https://example.test/preview/""#));
    assert!(index.contains(r#"src="/preview/-/raw/assets/diagram.svg""#));
    assert!(index.contains(r#"src="/preview/-/raw/assets/diagram%20space.svg""#));
    assert!(index.contains(r#"src="/preview/-/raw/assets/%E5%9B%BE.svg""#));
    assert!(index.contains(r#"src="/preview/-/raw/assets/100%25.svg""#));
    assert!(index.contains(r#"href="/preview/notes/with%20space.md""#));
    assert!(index.contains(r#"href="/preview/notes/%E4%BD%A0%E5%A5%BD.md""#));
    assert!(index.contains(r#"href="/preview/notes/100%25.md""#));
    assert!(index.contains(r#"<html lang="en">"#));
    let redirect = std::fs::read_to_string(root.join("dist/site/-/index.html")).unwrap();
    assert!(redirect.contains(r#"http-equiv="refresh" content="0; url=/preview/""#));
    assert!(redirect.contains(r#"href="/preview/">Go to Home</a>"#));
    assert!(redirect.contains(r#"name="robots" content="noindex, nofollow""#));
    let health = std::fs::read_to_string(root.join("dist/site/-/health/index.html")).unwrap();
    assert!(health.contains(">Health</h1>"));
    assert!(health.contains("Check status: Passed"));
    assert!(health.contains("<li>Warnings: 0</li>"));
    assert!(health.contains(&format!(r#""dataBaseUrl":"/preview/-/data/{artifact_id}""#)));
    let headers = std::fs::read_to_string(root.join("dist/site/_headers")).unwrap();
    assert!(headers.contains("Content-Security-Policy: default-src 'self'"));
    assert!(headers.contains("script-src 'self'"));
    assert!(!headers.contains("script-src 'self' 'unsafe-inline'"));
    let entry_html =
        std::fs::read_to_string(root.join("dist/site/notes/static-site.md/index.html")).unwrap();
    assert!(entry_html.contains(r#"id="details""#));
    assert!(entry_html.contains("The neutral homepage body is present."));
    assert!(entry_html.contains("<div data-forma-app-root>"));
    for (id, label) in [("root", "Root"), ("entry-top", "Entry top")] {
        assert_eq!(entry_html.matches(&format!(r#"id="{id}""#)).count(), 1);
        assert!(entry_html.contains(&format!(r#"<h2 id="{id}">"#)));
        assert!(entry_html.contains(&format!("href=\"#{id}\">{label} title link</a>")));
    }
    assert!(entry_html.contains(r#"<header class="flex flex-col gap-3" id="entry-top-">"#));
    let variant_html =
        std::fs::read_to_string(root.join("dist/site/notes/static-site.zh-hans.md/index.html"))
            .unwrap();
    assert!(variant_html.contains("本地化正文"));
    assert!(variant_html.contains(r#"<html lang="zh-Hans">"#));
    let table_html =
        std::fs::read_to_string(root.join("dist/site/-/views/notes/index.html")).unwrap();
    assert!(table_html.contains("<table"));
    let before = table_html
        .find("Browse guide and feature demonstration pages as a structured table.")
        .unwrap();
    let projection = table_html.find("aria-label=\"View projection\"").unwrap();
    let after = table_html.find("<h2 id=\"after-the-projection\">").unwrap();
    assert!(before < projection && projection < after, "{table_html}");
    assert!(!table_html.contains("&lt;!-- forma:content --&gt;"));
    let kanban_html =
        std::fs::read_to_string(root.join("dist/site/-/views/tasks/index.html")).unwrap();
    assert!(kanban_html.contains(r#"aria-label="View projection""#));
    let graph_html =
        std::fs::read_to_string(root.join("dist/site/-/views/graph/index.html")).unwrap();
    assert!(graph_html.contains(">Nodes</h2>"));
    let sitemap = std::fs::read_to_string(root.join("dist/site/sitemap.xml")).unwrap();
    assert!(sitemap.contains("https://example.test/preview/notes/static-site.md"));
    assert!(sitemap.contains("https://example.test/preview/~"));
    assert!(sitemap.contains("https://example.test/preview/-/health"));
    assert!(!sitemap.contains("https://example.test/preview/-</loc>"));
    assert!(!sitemap.contains("https://example.test/preview/-/</loc>"));
    let robots = std::fs::read_to_string(root.join("dist/site/robots.txt")).unwrap();
    assert!(robots.contains("Sitemap: https://example.test/preview/sitemap.xml"));
    let not_found = std::fs::read_to_string(root.join("dist/site/404.html")).unwrap();
    assert!(not_found.contains(r#"name="robots" content="noindex, nofollow""#));
    let artifact_files = collect_files(&root.join("dist/site"));
    let html_count = artifact_files
        .iter()
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "html")
        })
        .count();
    assert_eq!(
        html_count as u64,
        result["counts"]["pages"].as_u64().unwrap()
    );
    let mut page_titles = std::collections::BTreeSet::new();
    let mut page_descriptions = std::collections::BTreeSet::new();
    let mut page_canonicals = std::collections::BTreeSet::new();
    for path in &artifact_files {
        let contents = std::fs::read(path).unwrap();
        if let Ok(text) = std::str::from_utf8(&contents) {
            assert!(
                !text.contains(root.to_string_lossy().as_ref()),
                "{}",
                path.display()
            );
            assert!(!text.contains("LOCAL_ONLY_SENTINEL"), "{}", path.display());
            assert!(!text.contains("/rpc"), "{}", path.display());
            if path
                .extension()
                .is_some_and(|extension| extension == "html")
                && !text.contains(r#"name="robots" content="noindex, nofollow""#)
            {
                let title = html_between(text, "<title>", "</title>").to_string();
                let description =
                    html_attribute(text, r#"<meta name="description" content=""#).to_string();
                let canonical = html_attribute(text, r#"<link rel="canonical" href=""#).to_string();
                assert!(
                    page_titles.insert(title),
                    "duplicate page title: {}",
                    path.display()
                );
                assert!(
                    page_descriptions.insert(description),
                    "duplicate page description: {}",
                    path.display()
                );
                assert!(
                    page_canonicals.insert(canonical),
                    "duplicate canonical URL: {}",
                    path.display()
                );
            }
        }
    }
    let first_digest = tree_digest(&root.join("dist/site"));
    assert_eq!(std::fs::read_to_string(&entry).unwrap(), source);

    std::fs::write(root.join("dist/site/stale.txt"), "stale").unwrap();
    let second = forma(&root)
        .args([
            "site",
            "build",
            "--out",
            "dist/site",
            "--base-url",
            "https://example.test",
            "--root-path",
            "/preview",
            "--json",
        ])
        .output()
        .expect("second forma site build should run");
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert!(!root.join("dist/site/stale.txt").exists());
    assert_eq!(
        std::fs::read_to_string(data_root.join("dashboard.json")).unwrap(),
        dashboard
    );
    assert_eq!(tree_digest(&root.join("dist/site")), first_digest);
    assert_eq!(std::fs::read_to_string(&entry).unwrap(), source);

    // The published resource bytes are part of the build identity.
    std::fs::write(
        root.join("assets/diagram.svg"),
        "<svg><title>Updated diagram</title></svg>",
    )
    .unwrap();
    let changed = forma(&root)
        .args([
            "site",
            "build",
            "--out",
            "dist/site",
            "--base-url",
            "https://example.test",
            "--root-path",
            "/preview",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(changed.status.success());
    let changed: Value = serde_json::from_slice(&changed.stdout).unwrap();
    assert_ne!(changed["artifactId"], artifact_id);
    assert!(!data_root.exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn site_build_keeps_directories_and_exact_index_documents_distinct() {
    let root = fixture_root("site-build-directories");
    std::fs::create_dir_all(&root).unwrap();
    copy_starter_workspace(&root);
    let config_path = root.join(".forma/spaces/notes.md");
    let config = std::fs::read_to_string(&config_path)
        .unwrap()
        .replace("\r\n", "\n");
    std::fs::write(
        &config_path,
        config.replace(
            "  - \"notes/**/*.md\"\n",
            "  - \"notes/**/*.md\"\n  - \"notes/**/*.mdx\"\n",
        ),
    )
    .unwrap();
    for (path, title) in [
        ("notes/deep/inner.md", "Inner"),
        ("notes/guide/index.md", "Guide Document"),
        ("notes/guide/setup.md", "Setup"),
        ("notes/quick start.md", "Quick Start Overview"),
        ("notes/quick start/basics.md", "Basics"),
    ] {
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        std::fs::write(
            root.join(path),
            format!(
                "---\nkind: note\ntitle: {title}\nsummary: {title} fixture.\n---\n\n# {title}\n"
            ),
        )
        .unwrap();
    }
    std::fs::write(
        root.join("notes/guide/.index.md"),
        "---\ntitle: Guide Overview\nsummary: Guide metadata.\n---\n\n# Guide Overview\n\nBefore.[^hint]\n\n```md\n<!-- forma:content -->\n```\n\n<!-- forma:content -->\n\n## After the list\n\n[^hint]: Across the list.\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("notes/intro-only")).unwrap();
    std::fs::write(
        root.join("notes/intro-only/.index.md"),
        "# Only a directory introduction\n\nStandalone directory prose.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("notes/intro-only/.forma.md"),
        "# No nested workspace\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("notes/mdx-only")).unwrap();
    std::fs::write(
        root.join("notes/mdx-only/index.mdx"),
        "---\ntitle: MDX Overview\nsummary: Directory with one MDX document.\n---\n\n# MDX Overview\n\n## Getting Started\n",
    )
    .unwrap();

    let output = forma(&root)
        .args([
            "site",
            "build",
            "--out",
            "dist/site",
            "--base-url",
            "https://example.test",
            "--root-path",
            "/preview",
            "--json",
        ])
        .output()
        .expect("forma site build should run");
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );

    let read = |path: &str| std::fs::read_to_string(root.join("dist/site").join(path)).unwrap();
    let notes = read("notes/index.html");
    assert!(notes.contains("<title>notes · "), "{notes}");
    assert!(notes.contains("href=\"/preview/notes/deep\""), "{notes}");
    assert!(
        notes.contains("href=\"/preview/notes/guide\">Guide Overview</a>"),
        "{notes}"
    );
    assert!(read("notes/deep/index.html").contains("Inner"));
    let guide = read("notes/guide/index.html");
    assert!(guide.contains(r#"href="/preview/notes/guide/index.md">Guide Document</a>"#));
    assert!(guide.contains("Guide metadata."));
    assert!(guide.contains(r#"title="notes/guide">notes/guide</code>"#));
    assert!(guide.contains("&lt;!-- forma:content --&gt;"));
    assert!(guide.contains("Across the list."));
    assert!(guide.find("Before.").unwrap() < guide.find(">Guide Document</a>").unwrap());
    assert!(
        guide.find(">Guide Document</a>").unwrap() < guide.find(">After the list</h2>").unwrap()
    );
    let intro_only = read("notes/intro-only/index.html");
    assert!(intro_only.contains(">Only a directory introduction</h1>"));
    assert!(intro_only.contains("Standalone directory prose."));
    assert!(!root.join("dist/site/notes/guide/.index.md").exists());
    assert!(read("notes/guide/index.md/index.html").contains("data-static-entry-id"));
    assert!(guide.contains(r#"href="/preview/notes/guide/setup.md">Setup</a>"#));
    assert!(!guide.contains(r#"href="/preview/notes/guide""#));
    let mdx_directory = read("notes/mdx-only/index.html");
    assert!(mdx_directory.contains(">mdx-only</h1>"));
    assert!(mdx_directory.contains(r#"href="/preview/notes/mdx-only/index.mdx">MDX Overview</a>"#));
    assert!(!mdx_directory.contains(r#"id="getting-started""#));
    let mdx_document = read("notes/mdx-only/index.mdx/index.html");
    assert!(mdx_document.contains("data-static-entry-id"));
    assert!(mdx_document.contains(r#"id="getting-started""#));
    let sitemap = read("sitemap.xml");
    assert!(!sitemap.contains("/.index.md"));
    assert!(!sitemap.contains("/.forma.md"));
    assert!(sitemap.contains("<loc>https://example.test/preview/notes/mdx-only</loc>"));
    assert!(sitemap.contains("<loc>https://example.test/preview/notes/mdx-only/index.mdx</loc>"));
    let quick_start = read("notes/quick start/index.html");
    assert!(quick_start.contains(">quick start</h1>"));
    assert!(read("notes/quick start.md/index.html").contains(">Quick Start Overview</h1>"));
    assert!(quick_start.contains(r#"href="/preview/notes/quick%20start/basics.md">Basics</a>"#));
    // Home is the root directory's page, so it lists the root folders too.
    let home = read("index.html");
    assert!(home.contains("href=\"/preview/notes\""), "{home}");
    assert!(sitemap.contains("/preview/notes/deep"), "{sitemap}");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn site_build_keeps_directory_links_out_of_resource_inventory() {
    let root = fixture_root("site-directory-link-resources");
    std::fs::create_dir_all(&root).unwrap();
    copy_starter_workspace(&root);
    std::fs::create_dir_all(root.join("notes/source.txt")).unwrap();
    std::fs::write(root.join("notes/source.txt/index.md"), "---\nkind: note\ntitle: Source index\nsummary: Exact index document fixture.\n---\n\n# Source index\n\n## Details\n").unwrap();
    std::fs::write(
        root.join("notes/source.txt/.index.md"),
        "# Source folder\n\n## Details\n",
    )
    .unwrap();
    std::fs::write(root.join("notes/intro.md"), "---\nkind: note\ntitle: Intro\nsummary: Sidecar link fixture.\n---\n\n# Intro\n\n[Source folder](./source.txt#details)\n\n[Source document](./source.txt/index.md#details)\n").unwrap();
    let output = forma(&root)
        .args([
            "site",
            "build",
            "--out",
            "dist/site",
            "--base-url",
            "https://example.test",
            "--root-path",
            "/preview",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let html = std::fs::read_to_string(root.join("dist/site/notes/intro.md/index.html")).unwrap();
    assert!(
        html.contains("/preview/notes/source.txt/index.md#details"),
        "{html}"
    );
    assert!(html.contains("/preview/notes/source.txt#details"), "{html}");
    assert!(!root.join("dist/site/-/raw/notes/source.txt").exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn json_sidecar_keeps_its_entry_route_and_exports_explicit_raw_links() {
    let root = fixture_root("site-json-sidecar");
    copy_starter_workspace(&root);
    let source = b"{\"status\":\"published\"}\n";
    std::fs::write(root.join("notes/record.json"), source).unwrap();
    std::fs::write(root.join("notes/draft.json"), b"{}\n").unwrap();
    std::fs::write(
        root.join("uncollected.md"),
        "[Uncollected download](/-/raw/notes/draft.json)\n",
    )
    .unwrap();
    let sidecar = "notes/record.json.md";
    let content = "---\nkind: note\ntitle: Record\nsummary: JSON resource description.\n---\n\n[Record](./record.json)\n\n[Draft](./draft.json)\n";
    std::fs::write(root.join(sidecar), content).unwrap();

    let build = || {
        forma(&root)
            .args([
                "site",
                "build",
                "--out",
                "dist/site",
                "--base-url",
                "https://example.test",
                "--root-path",
                "/preview",
                "--json",
            ])
            .output()
            .unwrap()
    };
    let build_and_read_sidecar = || {
        let output = build();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        std::fs::read_to_string(root.join("dist/site").join(sidecar).join("index.html")).unwrap()
    };
    let exported = root.join("dist/site/-/raw/notes");
    let html = build_and_read_sidecar();
    assert!(html.contains(r#"href="/preview/notes/record.json.md">Record</a>"#));
    assert!(!html.contains("/preview/-/raw/notes/record.json"));
    assert!(!exported.join("record.json").exists());

    let download = "[Download JSON](/-/raw/notes/record.json?download=1#data)";
    std::fs::write(root.join(sidecar), format!("{content}\n{download}\n")).unwrap();
    let rendered = forma_core::render_file(&root, sidecar, "markdown").unwrap();
    assert_eq!(rendered.file.path, sidecar);
    let markdown = rendered.render.markdown.unwrap();
    assert!(markdown.contains("[Record](./record.json)"));
    assert!(markdown.contains(download));

    let html = build_and_read_sidecar();
    assert!(
        html.contains(
            r#"href="/preview/-/raw/notes/record.json?download=1#data">Download JSON</a>"#
        )
    );
    assert!(html.contains(r#"href="/preview/notes/record.json.md">Record</a>"#));
    assert!(!html.contains("/preview/-/raw/notes/draft.json"));
    assert_eq!(std::fs::read(exported.join("record.json")).unwrap(), source);
    assert!(!exported.join("draft.json").exists());
    assert!(!root.join("dist/site/notes/record.json").exists());

    std::fs::write(
        root.join("notes/missing-resource.md"),
        "---\nkind: note\ntitle: Missing resource\nsummary: Explicit download without an original.\n---\n\n[Download missing JSON](/-/raw/notes/missing.json)\n",
    )
    .unwrap();
    let failed = build();
    assert!(!failed.status.success());
    let result: Value = serde_json::from_slice(&failed.stdout).unwrap();
    assert!(
        result["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|diagnostic| {
                diagnostic["code"] == "site.buildFailed"
                    && diagnostic["message"]
                        .as_str()
                        .is_some_and(|message| message.contains("notes/missing.json"))
            }),
        "{result}"
    );
    assert_eq!(std::fs::read(exported.join("record.json")).unwrap(), source);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn site_build_preflights_output_filesystem_equivalence_and_preserves_prior_artifact() {
    use forma_core::routes::taxonomy_term_route_path;
    use std::fs;
    use std::io::ErrorKind;

    let root = fixture_root("site-output-equivalence");
    copy_starter_workspace(&root);
    let output = root.join("dist/site");
    let build = || {
        let mut command = forma(&root);
        command.args([
            "site",
            "build",
            "--out",
            "dist/site",
            "--base-url",
            "https://example.test",
        ]);
        command
    };
    let first = build().arg("--json").output().unwrap();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stdout)
    );

    let pairs = [["é", "e\u{301}"], ["Ångström", "ångström"]];
    let equivalent = pairs.map(|[first, second]| {
        let probe = root.join("dist/probe");
        fs::create_dir(&probe).unwrap();
        fs::create_dir(probe.join(first)).unwrap();
        let equivalent = match fs::create_dir(probe.join(second)) {
            Ok(()) => false,
            Err(error) if error.kind() == ErrorKind::AlreadyExists => true,
            Err(error) => panic!("output fixture probe failed: {error}"),
        };
        fs::remove_dir_all(probe).unwrap();
        equivalent
    });
    let declare_term = |offset, id: &str| {
        fs::write(root.join(format!(".forma/spaces/output-term-{offset}.md")), format!(
            "---\nschemaVersion: 1\nkind: term\nid: {}\ntaxonomy: spaces\ntitle: Output term {offset}\n---\n",
            serde_json::to_string(id).unwrap()
        )).unwrap();
    };
    for (offset, id) in pairs.into_iter().flatten().enumerate() {
        declare_term(offset, id);
    }

    let check = forma(&root).args(["check", "--json"]).output().unwrap();
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );
    let result: Value = serde_json::from_slice(&check.stdout).unwrap();
    assert_eq!(result["status"], "passed", "{result}");

    fs::write(output.join("sentinel.txt"), "previous artifact").unwrap();
    let previous = tree_digest(&output);
    let unicode_build = build().arg("--json").output().unwrap();
    let unicode_result: Value = serde_json::from_slice(&unicode_build.stdout).unwrap();
    let assert_owners = |result: &Value, pair: [&str; 2]| {
        assert!(
            result["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|diagnostic| {
                    diagnostic["code"] == "route.staticOutputConflict"
                        && diagnostic["actual"].as_str().is_some_and(|actual| {
                            pair.iter()
                                .all(|id| actual.contains(&taxonomy_term_route_path("spaces", id)))
                        })
                }),
            "missing both owners for {pair:?}: {result}"
        );
    };
    if equivalent.into_iter().any(|value| value) {
        assert!(!unicode_build.status.success());
        for (pair, equivalent) in pairs.into_iter().zip(equivalent) {
            if equivalent {
                assert_owners(&unicode_result, pair);
            }
        }
        assert_eq!(tree_digest(&output), previous);
    } else {
        assert!(unicode_build.status.success(), "{unicode_result}");
        for (offset, id) in pairs.into_iter().flatten().enumerate() {
            let html =
                fs::read_to_string(output.join("~/spaces").join(id).join("index.html")).unwrap();
            assert!(html.contains(&format!("Output term {offset}")), "{id}");
            assert!(
                html.contains(&taxonomy_term_route_path("spaces", id)),
                "{id}"
            );
        }
    }

    // A portable file/directory overlap must not hide the filesystem-only groups.
    declare_term(4, "index.html/child");
    let encoded_prefix_owners = ["/~/A%CC%8Angstr%C3%B6m", "/~/%C3%85ngstr%C3%B6m"];
    let prefix_ids = ["A\u{30a}ngström", "Ångström/index.html"];
    for (offset, id) in prefix_ids.into_iter().enumerate() {
        fs::write(root.join(format!(".forma/spaces/output-taxonomy-{offset}.md")), format!(
            "---\nschemaVersion: 1\nkind: taxonomy\nid: {}\nmode: multiple\ntitle: Output taxonomy {offset}\n---\n",
            serde_json::to_string(id).unwrap()
        )).unwrap();
    }
    let prefix_probe = root.join("dist/prefix-probe");
    fs::create_dir(&prefix_probe).unwrap();
    fs::create_dir(prefix_probe.join("A\u{30a}ngström")).unwrap();
    let prefix_equivalent = match fs::create_dir(prefix_probe.join("Ångström")) {
        Ok(()) => false,
        Err(error) if error.kind() == ErrorKind::AlreadyExists => true,
        Err(error) => panic!("prefix fixture probe failed: {error}"),
    };
    fs::remove_dir_all(prefix_probe).unwrap();
    let previous = tree_digest(&output);
    let overlap = build().arg("--json").output().unwrap();
    assert!(!overlap.status.success());
    let overlap_result: Value = serde_json::from_slice(&overlap.stdout).unwrap();
    assert!(
        overlap_result["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|diagnostic| {
                diagnostic["code"] == "route.staticOutputConflict"
                    && diagnostic["actual"]
                        .as_str()
                        .is_some_and(|actual| actual.contains("index.html/child"))
            }),
        "{overlap_result}"
    );
    for (pair, equivalent) in pairs.into_iter().zip(equivalent) {
        if equivalent {
            assert_owners(&overlap_result, pair);
        }
    }
    if prefix_equivalent {
        assert!(
            overlap_result["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|diagnostic| {
                    diagnostic["code"] == "route.staticOutputConflict"
                        && diagnostic["actual"].as_str().is_some_and(|actual| {
                            actual.contains(encoded_prefix_owners[0])
                                && actual
                                    .contains(&format!("{}%2Findex.html", encoded_prefix_owners[1]))
                        })
                }),
            "{overlap_result}"
        );
    }
    assert_eq!(tree_digest(&output), previous);
    let text = build().output().unwrap();
    assert!(!text.status.success());
    let diagnostics = String::from_utf8(text.stderr).unwrap();
    for (pair, equivalent) in pairs.into_iter().zip(equivalent) {
        if equivalent {
            for id in pair {
                assert!(
                    diagnostics.contains(&taxonomy_term_route_path("spaces", id)),
                    "{diagnostics}"
                );
            }
        }
    }

    let long_id = "x".repeat(1024);
    let limit_probe = root.join("dist/limit-probe");
    fs::create_dir(&limit_probe).unwrap();
    let name_exceeds_limit = fs::create_dir(limit_probe.join(&long_id)).is_err();
    fs::remove_dir_all(limit_probe).unwrap();
    if name_exceeds_limit {
        declare_term(5, &long_id);
        let incomplete = build().arg("--json").output().unwrap();
        assert!(!incomplete.status.success());
        let result: Value = serde_json::from_slice(&incomplete.stdout).unwrap();
        assert!(
            result["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|diagnostic| {
                    diagnostic["code"] == "route.preflightIncomplete"
                        && diagnostic["actual"]
                            .as_str()
                            .is_some_and(|actual| actual.contains(&long_id))
                }),
            "{result}"
        );
        assert!(
            result["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .any(|diagnostic| { diagnostic["code"] == "route.staticOutputConflict" }),
            "{result}"
        );
        assert_eq!(tree_digest(&output), previous);
    }
    assert_eq!(fs::read_dir(root.join("dist")).unwrap().count(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn site_build_accepts_native_absolute_and_workspace_relative_output_paths() {
    let root = fixture_root("site-build-native-output");
    copy_starter_workspace(&root);
    let workspace = std::fs::canonicalize(&root).unwrap();
    let build = |destination: &Path| {
        forma(&root)
            .args(["site", "build", "--out"])
            .arg(destination)
            .args(["--base-url", "https://example.test", "--json"])
            .output()
            .unwrap()
    };
    let relative = Path::new("dist/site");
    let absolute = workspace.join(relative);
    for destination in [relative, absolute.as_path()] {
        let output = build(destination);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(absolute.join("index.html").is_file());
    }
    #[cfg(windows)]
    {
        let output = build(&root.join(relative));
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        let protected = build(&root.join(".FORMA").join("site"));
        assert!(!protected.status.success());
        assert!(String::from_utf8_lossy(&protected.stdout).contains("protected workspace state"));
    }

    let filesystem_root = workspace.ancestors().last().unwrap();
    for (destination, expected) in [
        (workspace.as_path(), "workspace root"),
        (filesystem_root, "filesystem root"),
        (Path::new("dist/../site"), "must not contain `..`"),
    ] {
        let output = build(destination);
        assert!(!output.status.success(), "{}", destination.display());
        assert!(
            String::from_utf8_lossy(&output.stdout).contains(expected),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
    assert!(!root.join("site").exists());
    assert!(!root.join(".forma/site").exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn site_build_rejects_workspace_root_as_output() {
    let root = fixture_root("site-build-unsafe-output");
    std::fs::create_dir_all(&root).unwrap();
    copy_starter_workspace(&root);
    let output = forma(&root)
        .args([
            "site",
            "build",
            "--out",
            ".",
            "--base-url",
            "https://example.test",
            "--json",
        ])
        .output()
        .expect("forma site build should run");
    assert!(!output.status.success());
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["diagnostics"][0]["code"], "site.buildFailed");
    assert!(
        result["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("workspace root")
    );
    assert!(root.join(FORMA_CONFIG_PATH).is_file());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn site_build_rejects_protected_or_unowned_output_directories() {
    let root = fixture_root("site-build-protected-output");
    std::fs::create_dir_all(&root).unwrap();
    copy_starter_workspace(&root);

    let protected = forma(&root)
        .args([
            "site",
            "build",
            "--out",
            ".forma/site",
            "--base-url",
            "https://example.test",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!protected.status.success());
    assert!(String::from_utf8_lossy(&protected.stdout).contains("protected workspace state"));

    std::fs::create_dir_all(root.join("dist/site")).unwrap();
    std::fs::write(root.join("dist/site/sentinel.txt"), "unowned").unwrap();
    let unowned = forma(&root)
        .args([
            "site",
            "build",
            "--out",
            "dist/site",
            "--base-url",
            "https://example.test",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!unowned.status.success());
    assert!(String::from_utf8_lossy(&unowned.stdout).contains("not owned by Forma"));
    assert_eq!(
        std::fs::read_to_string(root.join("dist/site/sentinel.txt")).unwrap(),
        "unowned"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(unix)]
#[test]
fn site_build_rejects_an_existing_output_symlink_without_touching_its_referent() {
    use std::os::unix::fs::symlink;

    let root = fixture_root("site-build-output-symlink");
    let referent = fixture_root("site-build-output-symlink-referent");
    std::fs::create_dir_all(root.join("dist")).unwrap();
    std::fs::create_dir_all(&referent).unwrap();
    std::fs::write(referent.join("sentinel.txt"), "must survive").unwrap();
    copy_starter_workspace(&root);
    symlink(&referent, root.join("dist/site")).unwrap();

    let output = forma(&root)
        .args([
            "site",
            "build",
            "--out",
            "dist/site",
            "--base-url",
            "https://example.test",
            "--json",
        ])
        .output()
        .expect("forma site build should run");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("symbolic link"));
    assert_eq!(
        std::fs::read_to_string(referent.join("sentinel.txt")).unwrap(),
        "must survive"
    );

    std::fs::remove_dir_all(root).unwrap();
    std::fs::remove_dir_all(referent).unwrap();
}

#[cfg(unix)]
#[test]
fn site_build_rejects_a_parent_symlink_without_touching_the_referent() {
    use std::os::unix::fs::symlink;

    let root = fixture_root("site-build-parent-symlink");
    let referent = fixture_root("site-build-parent-symlink-referent");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&referent).unwrap();
    std::fs::write(referent.join("sentinel.txt"), "must survive").unwrap();
    copy_starter_workspace(&root);
    symlink(&referent, root.join("dist")).unwrap();

    let output = forma(&root)
        .args([
            "site",
            "build",
            "--out",
            "dist/site",
            "--base-url",
            "https://example.test",
            "--json",
        ])
        .output()
        .expect("forma site build should run");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("traverse a symbolic link"));
    assert_eq!(
        std::fs::read_to_string(referent.join("sentinel.txt")).unwrap(),
        "must survive"
    );

    std::fs::remove_dir_all(root).unwrap();
    std::fs::remove_dir_all(referent).unwrap();
}

#[cfg(windows)]
#[test]
fn site_build_rejects_an_output_junction_and_its_children() {
    let root = fixture_root("site-build-output-junction");
    let referent = fixture_root("site-build-output-junction-referent");
    copy_starter_workspace(&root);
    std::fs::create_dir_all(&referent).unwrap();
    std::fs::write(referent.join("sentinel.txt"), "must survive").unwrap();
    let junction = root.join("junction");
    let created = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$ErrorActionPreference = 'Stop'; New-Item -ItemType Junction -Path $env:FORMA_TEST_JUNCTION -Target $env:FORMA_TEST_JUNCTION_TARGET | Out-Null",
        ])
        .env("FORMA_TEST_JUNCTION", &junction)
        .env("FORMA_TEST_JUNCTION_TARGET", &referent)
        .output()
        .unwrap();
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    for (destination, expected) in [
        ("junction", "must not be a symbolic link"),
        ("junction/site", "must not traverse a symbolic link"),
    ] {
        let output = forma(&root)
            .args([
                "site",
                "build",
                "--out",
                destination,
                "--base-url",
                "https://example.test",
                "--json",
            ])
            .output()
            .unwrap();
        assert!(!output.status.success(), "{destination}");
        let response = String::from_utf8_lossy(&output.stdout);
        assert!(response.contains(expected), "{response}");
    }
    assert_eq!(
        std::fs::read_to_string(referent.join("sentinel.txt")).unwrap(),
        "must survive"
    );
    assert!(!referent.join("site").exists());
    std::fs::remove_dir(junction).unwrap();
    std::fs::remove_dir_all(root).unwrap();
    std::fs::remove_dir_all(referent).unwrap();
}

#[cfg(unix)]
#[test]
fn site_build_rejects_unsafe_referenced_resources_and_preserves_prior_artifact() {
    use std::os::unix::fs::symlink;

    let root = fixture_root("site-resource-safety");
    let outside = fixture_root("site-resource-safety-outside");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    copy_starter_workspace(&root);
    let entry = root.join("notes/resource.md");
    std::fs::write(
        root.join("assets/candidate.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    )
    .unwrap();
    std::fs::write(
        &entry,
        "---\ntitle: Resource\nsummary: Resource fixture.\n---\n\n# Resource\n\n![Candidate](../assets/candidate.svg)\n",
    )
    .unwrap();
    let first = forma(&root)
        .args([
            "site",
            "build",
            "--out",
            "dist/site",
            "--base-url",
            "https://example.test",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let output_root = root.join("dist/site");
    std::fs::write(output_root.join("sentinel.txt"), "prior artifact").unwrap();
    let index_before = std::fs::read(output_root.join("index.html")).unwrap();

    let assert_rejected = |target: &str| {
        std::fs::write(
            &entry,
            format!(
                "---\ntitle: Resource\nsummary: Resource fixture.\n---\n\n# Resource\n\n![Candidate]({target})\n"
            ),
        )
        .unwrap();
        let result = forma(&root)
            .args([
                "site",
                "build",
                "--out",
                "dist/site",
                "--base-url",
                "https://example.test",
                "--json",
            ])
            .output()
            .unwrap();
        assert!(
            !result.status.success(),
            "unsafe resource unexpectedly published: {target}"
        );
        assert_eq!(
            std::fs::read_to_string(output_root.join("sentinel.txt")).unwrap(),
            "prior artifact"
        );
        assert_eq!(
            std::fs::read(output_root.join("index.html")).unwrap(),
            index_before
        );
        assert!(std::fs::read_dir(root.join("dist")).unwrap().all(|entry| {
            !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".forma-site-")
        }));
    };

    assert_rejected("../assets/missing.svg");

    std::fs::create_dir(root.join("assets/directory.svg")).unwrap();
    assert_rejected("../assets/directory.svg");

    symlink(
        root.join("assets/candidate.svg"),
        root.join("assets/leaf.svg"),
    )
    .unwrap();
    assert_rejected("../assets/leaf.svg");

    std::fs::write(outside.join("outside.svg"), "<svg/>").unwrap();
    symlink(&outside, root.join("linked-assets")).unwrap();
    assert_rejected("../linked-assets/outside.svg");

    let fifo = root.join("assets/pipe.svg");
    let mkfifo = Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(mkfifo.success());
    assert_rejected("../assets/pipe.svg");

    std::fs::remove_dir_all(root).unwrap();
    std::fs::remove_dir_all(outside).unwrap();
}

#[test]
fn reference_resolve_json_prints_direct_operation_result() {
    let root = fixture_root("reference-resolve-json");
    std::fs::create_dir_all(&root).unwrap();
    copy_starter_workspace(&root);
    std::fs::write(
        root.join("notes/source.md"),
        "---\nkind: note\ntitle: Source\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Source\n",
    )
    .unwrap();
    std::fs::write(
        root.join("notes/target.md"),
        "---\nkind: note\ntitle: Target\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n\n# Target\n",
    )
    .unwrap();

    let output = forma(&root)
        .args([
            "reference",
            "resolve",
            "--source",
            "notes/source.md",
            "--target",
            "target",
            "--intent",
            "link",
            "--json",
        ])
        .output()
        .expect("forma reference resolve should run");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["operation"], "reference.resolve");
    assert_eq!(value["target"]["path"], "notes/target.md");
    assert!(value.get("jsonrpc").is_none());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn workspace_explorer_json_preserves_generic_taxonomy_presentation() {
    let root = fixture_root("workspace-explorer-presentation");
    std::fs::create_dir_all(root.join(".forma/classification")).unwrap();
    std::fs::create_dir_all(root.join("docs")).unwrap();
    write_config(
        &root,
        r#"schemaVersion: 1
workspace:
  name: Explorer Presentation
  canonicalLanguage: en
  supportedLanguages: [en]
  timezone: UTC
imports:
  - .forma/classification/*.md
"#,
    );
    std::fs::write(
        root.join(".forma/classification/areas.md"),
        "---\nschemaVersion: 1\nkind: taxonomy\nid: areas\ntitle: Areas\nmode: multiple\ndisplay:\n  icon: shapes\n  color: \"#64748B\"\n---\n",
    )
    .unwrap();
    std::fs::write(
        root.join(".forma/classification/research.md"),
        "---\nschemaVersion: 1\nkind: term\ntaxonomy: areas\ntitle: Research\ndisplay:\n  icon: flask-conical\n  color: \"#4F7CAC\"\ninclude:\n  - docs/**/*.md\n---\n",
    )
    .unwrap();
    std::fs::write(
        root.join("docs/experiment.md"),
        "---\ntitle: Experiment\n---\n\n# Experiment\n",
    )
    .unwrap();

    let output = forma(&root)
        .args(["workspace", "explorer", "--json"])
        .output()
        .expect("forma workspace explorer should run");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["operation"], "workspace.explorer");
    assert_eq!(value["taxonomies"][0]["id"], "areas");
    assert_eq!(
        value["taxonomies"][0]["display"],
        serde_json::json!({"icon": "shapes", "color": "#64748B"})
    );
    assert_eq!(
        value["taxonomies"][0]["terms"][0]["display"],
        serde_json::json!({"icon": "flask-conical", "color": "#4F7CAC"})
    );
    assert_eq!(value["taxonomies"][0]["terms"][0]["entryCount"], 1);
    assert!(value.get("spaces").is_none());

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn check_json_prints_direct_operation_result() {
    let output = Command::new(env!("CARGO_BIN_EXE_forma"))
        .args(["check", "--json"])
        .output()
        .expect("forma check --json should run");

    assert!(!output.status.success());
    assert!(output.stderr.is_empty());

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(r#""schemaVersion":1"#));
    assert!(stdout.contains(r#""operation":"check""#));
    assert!(stdout.contains(r#""status":"failed""#));
    assert!(stdout.contains(r#""code":"config.readFailed""#));
    assert!(stdout.contains(r#""path":".forma.md""#));
    assert!(!stdout.contains(r#""jsonrpc""#));
}

#[test]
fn check_reports_unquoted_template_placeholders_before_creation() {
    let root = fixture_root("check-template");
    copy_starter_workspace(&root);
    let path = ".forma/spaces/templates/note.md";
    std::fs::write(root.join(path), "---\ntitle: {{ input.title }}\n---\n").unwrap();
    let output = forma(&root).args(["check", "--json"]).output().unwrap();
    assert!(!output.status.success());
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["status"], "failed");
    let diagnostic = result["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["path"] == path)
        .unwrap();
    assert_eq!(diagnostic["code"], "template.structuredInvalid");
    assert_eq!(diagnostic["location"]["field"], "title");
    let output = forma(&root).arg("check").output().unwrap();
    assert!(!output.status.success());
    let plain = String::from_utf8_lossy(&output.stdout);
    assert!(
        plain.contains(path) && plain.contains("Quote") && plain.contains("title"),
        "{plain}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn config_inspect_rejects_config_without_frontmatter() {
    let root = fixture_root("config-without-frontmatter");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join(FORMA_CONFIG_PATH),
        "schemaVersion: 1\nworkspace:\n  name: Raw YAML\n",
    )
    .unwrap();

    let output = forma(&root)
        .args(["config", "inspect", "--json"])
        .output()
        .expect("forma config inspect should run");

    assert!(!output.status.success());
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(r#""operation":"config.inspect""#));
    assert!(stdout.contains(r#""status":"failed""#));
    assert!(stdout.contains(r#""path":".forma.md""#));

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn config_summary_filters_content_group_and_opts_into_sources() {
    let root = fixture_root("config-summary");
    copy_starter_workspace(&root);

    let output = forma(&root)
        .args([
            "config",
            "summary",
            "--group",
            "tasks",
            "--sources",
            "--json",
        ])
        .output()
        .expect("forma config summary should run");

    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["operation"], "config.summary");
    assert_eq!(result["overview"]["contentGroups"], 1);
    assert_eq!(result["contentGroups"][0]["id"], "tasks");
    assert!(result["sources"].is_array());
    assert!(result.get("config").is_none());

    let default_output = forma(&root)
        .args(["config", "summary", "--json"])
        .output()
        .expect("forma config summary should run without optional flags");
    let default_result: Value = serde_json::from_slice(&default_output.stdout).unwrap();
    assert!(default_result.get("sources").is_none());

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn workspace_explain_json_supports_path_and_entry_locators() {
    let root = fixture_root("workspace-explain-cli");
    std::fs::create_dir_all(&root).unwrap();
    copy_starter_workspace(&root);
    std::fs::write(
        root.join("notes/explained.md"),
        "---\nkind: note\ntitle: Explained\nsummary: \"\"\ncreatedAt: \"2026-01-01T00:00:00Z\"\n---\n",
    )
    .unwrap();

    let by_path = forma(&root)
        .args(["workspace", "explain", "notes/explained.md", "--json"])
        .output()
        .expect("forma workspace explain should run");
    assert!(
        by_path.status.success(),
        "{}",
        String::from_utf8_lossy(&by_path.stderr)
    );
    let by_path: Value = serde_json::from_slice(&by_path.stdout).unwrap();
    assert_eq!(by_path["operation"], "workspace.explain");
    assert_eq!(by_path["target"]["path"], "notes/explained.md");
    assert_eq!(by_path["target"]["kind"], "content");
    assert_eq!(by_path["contentGroups"][0]["selected"], true);

    let by_entry = forma(&root)
        .args([
            "workspace",
            "explain",
            "--space",
            "notes",
            "explained",
            "--json",
        ])
        .output()
        .expect("forma workspace explain --space should run");
    assert!(
        by_entry.status.success(),
        "{}",
        String::from_utf8_lossy(&by_entry.stderr)
    );
    let by_entry: Value = serde_json::from_slice(&by_entry.stdout).unwrap();
    assert_eq!(by_entry["target"], by_path["target"]);

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn workspace_health_json_uses_operation_result_shape() {
    let root = workspace_health_warning_fixture("workspace-health-json");

    let output = forma(&root)
        .args(["workspace", "health", "--json"])
        .output()
        .expect("forma workspace health --json should run");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(r#""schemaVersion":1"#));
    assert!(stdout.contains(r#""operation":"workspace.health""#));
    assert!(stdout.contains(r#""status":"warning""#));
    assert!(stdout.contains(r#""category":"brokenReference""#));
    assert!(!stdout.contains(r#""jsonrpc""#));

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn workspace_health_human_output_reports_warning_summary() {
    let root = workspace_health_warning_fixture("workspace-health-human");

    let output = forma(&root)
        .args(["workspace", "health"])
        .output()
        .expect("forma workspace health should run");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("workspace health warning"));
    assert!(stdout.contains("warning workspaceHealth.brokenReference"));
    assert!(stdout.contains("notes/a.md"));

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn skills_get_builtin_core_prints_markdown_without_workspace_config() {
    let root = fixture_root("skills-builtin");
    std::fs::create_dir_all(&root).unwrap();

    let output = forma(&root)
        .args(["skills", "get", "forma-cli-core"])
        .output()
        .expect("forma skills get forma-cli-core should run");
    let json_output = forma(&root)
        .args(["skills", "get", "forma-cli-core", "--json"])
        .output()
        .expect("forma skills get --json should run");

    for result in [&output, &json_output] {
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(result.stderr.is_empty());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let json: Value = serde_json::from_slice(&json_output.stdout).unwrap();
    assert_eq!(json["operation"], "skills.get");
    assert_eq!(json["status"], "passed");
    assert_eq!(json["skill"]["id"], "forma-cli-core");
    assert_eq!(json["skill"]["source"], "builtIn");
    assert_eq!(json["skill"]["projection"], "section");
    assert_eq!(
        stdout.trim_end(),
        json["skill"]["content"].as_str().unwrap().trim_end()
    );
    assert!(stdout.contains("forma-source-ref: docs:agents.forma-cli-core"));

    let source = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("docs/agents/forma-cli-core.md"),
    )
    .unwrap();
    let (_, section) = source.split_once("\n## Agent Skill\n").unwrap();
    let section = section.split_once("\n## ").unwrap().0;
    let (_, projected) = stdout.split_once("\n## Agent Skill\n").unwrap();
    assert_eq!(projected.trim_end(), section.trim_end());
    assert!(!stdout.contains("## Reference"));

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn docs_list_and_get_expose_embedded_product_docs() {
    let root = fixture_root("docs-list-get");
    std::fs::create_dir_all(&root).unwrap();

    let list = forma(&root)
        .args(["docs", "list", "--json"])
        .output()
        .expect("forma docs list should run");

    assert!(
        list.status.success(),
        "{}",
        String::from_utf8_lossy(&list.stderr)
    );
    assert!(list.stderr.is_empty());
    let result: Value = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(result["operation"], "docs.list");
    assert_eq!(result["status"], "passed");
    let docs = result["docs"].as_array().unwrap();
    for id in [
        "workspace.configuration",
        "workspace.first-slice-config",
        "cli.view",
        "cli.site",
        "agents.forma-cli-core",
        "agents.workspace-example-accelerator",
        "agents.workspace-troubleshooting",
        "cli.docs",
    ] {
        assert!(docs.iter().any(|doc| doc["id"] == id), "missing {id}");
    }

    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for listed in docs {
        let id = listed["id"].as_str().unwrap();
        let markdown = forma(&root)
            .args(["docs", "get", id])
            .output()
            .expect("forma docs get should run");
        let json = forma(&root)
            .args(["docs", "get", id, "--json"])
            .output()
            .expect("forma docs get --json should run");

        for output in [&markdown, &json] {
            assert!(
                output.status.success(),
                "{id}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(output.stderr.is_empty(), "{id}");
        }

        let result: Value = serde_json::from_slice(&json.stdout).unwrap();
        assert_eq!(result["operation"], "docs.get", "{id}");
        assert_eq!(result["status"], "passed", "{id}");
        let doc = &result["doc"];
        for key in [
            "id", "path", "title", "summary", "audience", "surfaces", "skill", "order",
        ] {
            assert_eq!(doc[key], listed[key], "{id}: {key}");
        }

        let source = std::fs::read_to_string(repo.join(listed["path"].as_str().unwrap()))
            .expect("listed doc source should exist");
        let (_, body) = source
            .split_once("\n---\n")
            .expect("doc source should have YAML frontmatter");
        let body = body.trim_start_matches('\n').trim_end();
        assert!(!body.is_empty(), "{id}");
        assert_eq!(doc["body"].as_str().unwrap().trim_end(), body, "{id}");
        assert_eq!(
            String::from_utf8_lossy(&markdown.stdout).trim_end(),
            body,
            "{id}"
        );
    }

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn init_creates_minimal_workspace_and_agent_runtime_skill() {
    let root = fixture_root("init-minimal-workspace");
    std::fs::create_dir_all(&root).unwrap();

    let output = forma(&root)
        .args(["init", "--name", "Acme Content", "--json"])
        .output()
        .expect("forma init should run");

    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let stdout: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(stdout["operation"], "init");
    assert_eq!(stdout["status"], "passed");
    assert_eq!(stdout["workspace"]["name"], "Acme Content");
    assert!(
        stdout["writtenPaths"]
            .as_array()
            .unwrap()
            .iter()
            .any(|path| path == ".forma.md")
    );
    assert!(
        stdout["writtenPaths"]
            .as_array()
            .unwrap()
            .iter()
            .any(|path| path == ".agents/skills/forma-cli/SKILL.md")
    );

    let config = std::fs::read_to_string(root.join(FORMA_CONFIG_PATH)).unwrap();
    assert!(config.starts_with("---\n"));
    assert!(config.contains("name: \"Acme Content\""));
    assert!(config.contains("canonicalLanguage: \"en\""));
    assert!(config.contains("- \".forma/spaces/*.md\""));
    assert!(!root.join(".forma.yml").exists());
    assert!(!root.join("skills/forma-cli/SKILL.md").exists());
    assert!(!root.join("AGENTS.md").exists());

    let skill = std::fs::read_to_string(root.join(".agents/skills/forma-cli/SKILL.md")).unwrap();
    assert!(skill.contains("name: forma-cli"));
    assert!(skill.contains("forma skills get forma-cli-core"));
    assert!(skill.contains("forma config summary --json"));
    assert!(!skill.contains("forma config inspect --json"));
    assert!(!skill.contains("forma-source-ref"));
    assert!(skill.contains("workspace root"));

    let inspect = forma(&root)
        .args(["config", "inspect", "--json"])
        .output()
        .expect("forma config inspect should run after init");
    assert!(
        inspect.status.success(),
        "{}",
        String::from_utf8_lossy(&inspect.stderr)
    );
    let inspect_stdout = String::from_utf8_lossy(&inspect.stdout);
    assert!(inspect_stdout.contains(r#""operation":"config.inspect""#));
    assert!(inspect_stdout.contains(r#""name":"Acme Content""#));

    let check = forma(&root)
        .args(["check", "--json"])
        .output()
        .expect("forma check should run after init");
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    assert!(String::from_utf8_lossy(&check.stdout).contains(r#""status":"passed""#));

    let skills = forma(&root)
        .args(["skills", "list", "--json"])
        .output()
        .expect("forma skills list should run after init");
    assert!(
        skills.status.success(),
        "{}",
        String::from_utf8_lossy(&skills.stderr)
    );
    assert!(String::from_utf8_lossy(&skills.stdout).contains(r#""id":"forma-cli-core""#));

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn init_refuses_existing_config_without_overwriting() {
    let root = fixture_root("init-existing-config");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join(FORMA_CONFIG_PATH), "existing: true\n").unwrap();

    let output = forma(&root)
        .args(["init", "--name", "Acme Content", "--json"])
        .output()
        .expect("forma init should run");

    assert!(!output.status.success());
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(r#""operation":"init""#));
    assert!(stdout.contains(r#""status":"failed""#));
    assert!(stdout.contains(r#""code":"init.pathExists""#));
    assert_eq!(
        std::fs::read_to_string(root.join(FORMA_CONFIG_PATH)).unwrap(),
        "existing: true\n"
    );
    assert!(!root.join(".agents/skills/forma-cli/SKILL.md").exists());

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn init_ignores_legacy_yml_entrypoint() {
    let root = fixture_root("init-legacy-yml-ignored");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join(".forma.yml"), "legacy: true\n").unwrap();

    let output = forma(&root)
        .args(["init", "--name", "Acme Content", "--json"])
        .output()
        .expect("forma init should run");

    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(root.join(FORMA_CONFIG_PATH).is_file());
    assert_eq!(
        std::fs::read_to_string(root.join(".forma.yml")).unwrap(),
        "legacy: true\n"
    );

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn skills_list_json_discovers_builtin_and_configured_guideline_skills() {
    let root = fixture_root("skills-list");
    std::fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
    write_config(
        &root,
        "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/authoring.md\n",
    );
    std::fs::write(
        root.join("knowledge/guidelines/authoring.md"),
        "---\nskill:\n  id: markdown-authoring\n  title: Agent Markdown Authoring\n  description: Use for Markdown edits.\n---\n\n# Authoring\n\n## Purpose\n\nHuman-facing background.\n\n## Agent Skill\n\nFollow the workflow.\n\n## Reference\n\nFull reference material.\n",
    )
    .unwrap();

    let output = forma(&root)
        .args(["skills", "list", "--json"])
        .output()
        .expect("forma skills list --json should run");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(r#""operation":"skills.list""#));
    assert!(stdout.contains(r#""id":"forma-cli-core""#));
    assert!(stdout.contains(r#""id":"markdown-authoring""#));
    assert!(stdout.contains(r#""sourcePath":"knowledge/guidelines/authoring.md""#));

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn skills_get_workspace_skill_prints_markdown_for_agent_consumption() {
    let root = fixture_root("skills-get");
    std::fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
    write_config(
        &root,
        "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/authoring.md\n",
    );
    std::fs::write(
        root.join("knowledge/guidelines/authoring.md"),
        "---\nskill:\n  id: markdown-authoring\n  title: Agent Markdown Authoring\n  description: Use for Markdown edits.\n---\n\n# Authoring\n\n## Purpose\n\nHuman-facing background.\n\n## Agent Skill\n\nFollow the workflow.\n\n## Reference\n\nFull reference material.\n",
    )
    .unwrap();

    let output = forma(&root)
        .args(["skills", "get", "markdown-authoring"])
        .output()
        .expect("forma skills get should run");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("forma-source-ref: workspace:knowledge/guidelines/authoring.md"));
    assert!(stdout.contains("## Agent Skill"));
    assert!(stdout.contains("Follow the workflow."));
    assert!(!stdout.contains("Human-facing background."));
    assert!(!stdout.contains("Full reference material."));
    assert!(!stdout.contains(r#""operation":"skills.get""#));

    let full_output = forma(&root)
        .args(["skills", "get", "markdown-authoring", "--full"])
        .output()
        .expect("forma skills get --full should run");

    assert!(
        full_output.status.success(),
        "{}",
        String::from_utf8_lossy(&full_output.stderr)
    );
    let full_stdout = String::from_utf8_lossy(&full_output.stdout);
    assert!(full_stdout.contains("Human-facing background."));
    assert!(full_stdout.contains("Full reference material."));

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn skills_get_markdown_output_reports_diagnostics_to_stderr() {
    let root = fixture_root("skills-get-diagnostics");
    std::fs::create_dir_all(root.join("knowledge/guidelines")).unwrap();
    write_config(
        &root,
        "schemaVersion: 1\nworkspace:\n  name: Acme Content\n  canonicalLanguage: en\n  supportedLanguages: [en]\n  timezone: UTC\nguidelines:\n  - knowledge/guidelines/authoring.md\n  - knowledge/guidelines/first-duplicate.md\n  - knowledge/guidelines/second-duplicate.md\n",
    );
    std::fs::write(
        root.join("knowledge/guidelines/authoring.md"),
        "---\nskill:\n  id: markdown-authoring\n  title: Agent Markdown Authoring\n  description: Use for Markdown edits.\n---\n\n# Authoring\n\n## Agent Skill\n\nFollow the workflow.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("knowledge/guidelines/first-duplicate.md"),
        "---\nskill:\n  id: duplicate-workflow\n  title: Duplicate One\n  description: Route the first duplicate workflow.\n  projection: full\n---\n\n# Duplicate One\n",
    )
    .unwrap();
    std::fs::write(
        root.join("knowledge/guidelines/second-duplicate.md"),
        "---\nskill:\n  id: duplicate-workflow\n  title: Duplicate Two\n  description: Route the second duplicate workflow.\n  projection: full\n---\n\n# Duplicate Two\n",
    )
    .unwrap();

    let output = forma(&root)
        .args(["skills", "get", "markdown-authoring"])
        .output()
        .expect("forma skills get should run");

    assert!(!output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Follow the workflow."));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("error skills.duplicateId"));

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn create_list_and_inspect_use_operation_json() {
    let root = fixture_root("starter-flow");
    let home = fixture_root("starter-flow-home-without-git-config");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    copy_starter_workspace(&root);
    assert!(root.join(FORMA_CONFIG_PATH).is_file());
    assert!(root.join("notes").is_dir());

    let create = forma(&root)
        .env("HOME", &home)
        .args([
            "create",
            "tasks",
            "--input",
            "title=User Registration",
            "--json",
        ])
        .output()
        .expect("forma create should run");

    assert!(
        create.status.success(),
        "{}",
        String::from_utf8_lossy(&create.stderr)
    );
    let create_stdout = String::from_utf8_lossy(&create.stdout);
    assert!(create_stdout.contains(r#""operation":"create""#));
    assert!(create_stdout.contains(r#""status":"passed""#));
    assert!(root.join("tasks/user-registration.md").is_file());
    let source = std::fs::read_to_string(root.join("tasks/user-registration.md")).unwrap();
    let fields = forma_core::FormaMarkdownDocument::parse(&source)
        .frontmatter
        .value
        .unwrap();
    assert_eq!(fields["priority"].as_str(), Some("medium"));
    assert!(fields.get("dueDate").is_none());

    let list = forma(&root)
        .args(["list", "--space", "tasks", "--json"])
        .output()
        .expect("forma list should run");

    assert!(
        list.status.success(),
        "{}",
        String::from_utf8_lossy(&list.stderr)
    );
    let list_stdout = String::from_utf8_lossy(&list.stdout);
    assert!(list_stdout.contains(r#""operation":"list""#));
    assert!(list_stdout.contains(r#""path":"tasks/user-registration.md""#));

    let inspect = forma(&root)
        .args(["inspect", "--space", "tasks", "user-registration", "--json"])
        .output()
        .expect("forma inspect should run");

    assert!(
        inspect.status.success(),
        "{}",
        String::from_utf8_lossy(&inspect.stderr)
    );
    let inspect_stdout = String::from_utf8_lossy(&inspect.stdout);
    assert!(inspect_stdout.contains(r#""operation":"inspect""#));
    assert!(inspect_stdout.contains(r#""title":"User Registration""#));

    let config = forma(&root)
        .args(["config", "inspect", "--json"])
        .output()
        .expect("forma config inspect should run");

    assert!(
        config.status.success(),
        "{}",
        String::from_utf8_lossy(&config.stderr)
    );
    let config_stdout = String::from_utf8_lossy(&config.stdout);
    assert!(config_stdout.contains(r#""operation":"config.inspect""#));
    assert!(config_stdout.contains(r#""workspace":{"#));
    assert!(config_stdout.contains(r#""timezone":"UTC""#));

    std::fs::remove_dir_all(root).unwrap();
    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn repository_workspace_config_exposes_target_spaces_and_views() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = forma(&root)
        .args(["config", "inspect", "--json"])
        .output()
        .expect("forma config inspect should run");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let config_stdout = String::from_utf8_lossy(&output.stdout);
    assert!(config_stdout.contains(r#""operation":"config.inspect""#));
    assert!(config_stdout.contains(r#""canonicalLanguage":"en""#));
    assert!(config_stdout.contains(r#""supportedLanguages":["en"]"#));
    assert!(config_stdout.contains(r#""guidelines""#));
    assert!(config_stdout.contains(r#""knowledge/guidelines/forma-workspace-operations.md""#));
    for space in [
        "architecture",
        "concepts",
        "decisions",
        "design",
        "discovery",
        "experiments",
        "guidelines",
        "members",
        "metrics",
        "planning",
        "product",
        "proposals",
        "releases",
        "tasks",
        "test-cases",
        "user-stories",
        "workspace",
    ] {
        assert!(config_stdout.contains(&format!(r#""{space}":"#)));
    }
    for template in [
        "experiment.md",
        "content.md",
        "member-note.md",
        "metric.md",
        "proposal.md",
        "release.md",
        "task.md",
        "test-case.md",
        "user-story.md",
    ] {
        assert!(
            root.join(".forma/spaces/templates")
                .join(template)
                .is_file(),
            "missing template {template}"
        );
    }

    let tasks_list = forma(&root)
        .args(["list", "--space", "tasks", "--json"])
        .output()
        .expect("forma list --space tasks should run");
    assert!(tasks_list.status.success());
    let tasks_stdout = String::from_utf8_lossy(&tasks_list.stdout);
    assert!(tasks_stdout.contains(r#""path":"knowledge/tasks/"#));

    let task_inspect = forma(&root)
        .args([
            "inspect",
            "knowledge/tasks/replace-knowledge-workflow-mechanics-with-forma-cli.md",
            "--json",
        ])
        .output()
        .expect("forma inspect task should run");
    assert!(
        task_inspect.status.success(),
        "{}",
        String::from_utf8_lossy(&task_inspect.stderr)
    );
    let task_inspect_stdout = String::from_utf8_lossy(&task_inspect.stdout);
    assert!(task_inspect_stdout.contains(r#""guidelines":["#));
    assert!(task_inspect_stdout.contains(r#""knowledge/guidelines/task-selection.md""#));

    let product_list = forma(&root)
        .args(["list", "--space", "product", "--json"])
        .output()
        .expect("forma list --space product should run");
    assert!(product_list.status.success());
    let product_stdout = String::from_utf8_lossy(&product_list.stdout);
    assert!(product_stdout.contains(r#""path":"knowledge/product/"#));

    let design_list = forma(&root)
        .args(["list", "--space", "design", "--json"])
        .output()
        .expect("forma list --space design should run");
    assert!(design_list.status.success());
    let design_stdout = String::from_utf8_lossy(&design_list.stdout);
    assert!(design_stdout.contains(r#""path":"knowledge/design/"#));
}

#[test]
fn repository_release_create_contract_previews_versioned_record() {
    let repository_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = fixture_root("repository-release-create-contract");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::copy(repository_root.join(".forma.md"), root.join(".forma.md")).unwrap();
    copy_dir_recursive(
        &repository_root.join(".forma/spaces"),
        &root.join(".forma/spaces"),
    );
    copy_dir_recursive(
        &repository_root.join(".forma/views"),
        &root.join(".forma/views"),
    );
    copy_dir_recursive(
        &repository_root.join("knowledge/guidelines"),
        &root.join("knowledge/guidelines"),
    );
    let expected_path = "knowledge/releases/forma-v0.1.26.md";

    let missing_version = forma(&root)
        .args(["create", "releases", "--preview", "--json"])
        .output()
        .expect("forma create releases without a version should run");
    assert!(!missing_version.status.success());
    let missing_version: Value = serde_json::from_slice(&missing_version.stdout)
        .expect("failed preview output should be valid JSON");
    assert_eq!(missing_version["operation"], "create.preview");
    assert_eq!(missing_version["status"], "failed");
    assert_eq!(
        missing_version["diagnostics"][0]["code"],
        "operation.inputInvalid"
    );

    let default_title = forma(&root)
        .args([
            "create",
            "releases",
            "--input",
            "version=0.1.26",
            "--preview",
            "--json",
        ])
        .output()
        .expect("forma create releases --preview should run");
    assert!(
        default_title.status.success(),
        "{}",
        String::from_utf8_lossy(&default_title.stderr)
    );

    let default_title: Value =
        serde_json::from_slice(&default_title.stdout).expect("preview output should be valid JSON");
    assert_eq!(default_title["operation"], "create.preview");
    assert_eq!(default_title["target"]["path"], expected_path);
    assert_eq!(default_title["inputs"]["title"]["source"], "default");
    assert_eq!(default_title["inputs"]["title"]["value"], "Forma v0.1.26");
    assert_eq!(
        default_title["content"]["frontmatter"]["title"],
        "Forma v0.1.26"
    );
    assert_eq!(
        default_title["content"]["frontmatter"]["version"],
        "v0.1.26"
    );
    assert_eq!(default_title["content"]["frontmatter"]["summary"], "");
    assert!(
        default_title["content"]["body"]
            .as_str()
            .expect("preview body should be a string")
            .contains("# Forma v0.1.26")
    );
    assert!(!root.join(expected_path).exists());

    let explicit_title = forma(&root)
        .args([
            "create",
            "releases",
            "--input",
            "version=0.1.26",
            "--input",
            "title=Forma v0.1.26 Public Preview",
            "--preview",
            "--json",
        ])
        .output()
        .expect("forma create releases with an explicit title should run");
    assert!(
        explicit_title.status.success(),
        "{}",
        String::from_utf8_lossy(&explicit_title.stderr)
    );

    let explicit_title: Value = serde_json::from_slice(&explicit_title.stdout)
        .expect("preview output should be valid JSON");
    assert_eq!(explicit_title["target"]["path"], expected_path);
    assert_eq!(explicit_title["inputs"]["title"]["source"], "explicit");
    assert_eq!(
        explicit_title["content"]["frontmatter"]["title"],
        "Forma v0.1.26 Public Preview"
    );
    assert_eq!(
        explicit_title["content"]["frontmatter"]["version"],
        "v0.1.26"
    );
    assert!(
        explicit_title["content"]["body"]
            .as_str()
            .expect("preview body should be a string")
            .contains("# Forma v0.1.26 Public Preview")
    );
    assert!(!root.join(expected_path).exists());

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn starter_workspace_config_exposes_expected_spaces_and_excludes_removed_spaces() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let workspace = root.join("examples/getting-started-workspace");
    let workspace = workspace
        .to_str()
        .expect("workspace path should be valid UTF-8");
    let output = forma(&root)
        .args(["--workspace", workspace, "config", "inspect", "--json"])
        .output()
        .expect("forma --workspace examples/getting-started-workspace config inspect should run");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let config_stdout: Value =
        serde_json::from_slice(&output.stdout).expect("config inspect output should be valid JSON");
    assert_eq!(
        config_stdout["operation"],
        Value::String("config.inspect".to_string())
    );
    let config_spaces = config_stdout
        .get("config")
        .and_then(Value::as_object)
        .and_then(|config| config.get("spaces").and_then(Value::as_object))
        .expect("config JSON should contain spaces");

    for space in ["notes", "tasks", "members", "guidelines"] {
        assert!(config_spaces.contains_key(space));
    }
    for space in ["todos", "users", "decisions", "proposals"] {
        assert!(!config_spaces.contains_key(space));
    }
}

#[test]
fn numeric_schema_fixture_checks_yaml_scalar_types() {
    let repository_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let workspace_root = repository_root.join("crates/forma-core/tests/fixtures/numeric-schema");
    let workspace = workspace_root
        .to_str()
        .expect("numeric schema fixture path should be valid UTF-8");

    let check = forma(&repository_root)
        .args(["--workspace", workspace, "check", "--json"])
        .output()
        .expect("numeric schema fixture check should run");
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    let check_result: Value =
        serde_json::from_slice(&check.stdout).expect("fixture check output should be JSON");
    assert_eq!(check_result["status"], "passed");
    assert_eq!(check_result["summary"]["errors"], 0);

    let inspect = forma(&repository_root)
        .args([
            "--workspace",
            workspace,
            "inspect",
            "measurements/reading.md",
            "--json",
        ])
        .output()
        .expect("numeric schema fixture inspect should run");
    assert!(
        inspect.status.success(),
        "{}",
        String::from_utf8_lossy(&inspect.stderr)
    );
    let inspect_result: Value =
        serde_json::from_slice(&inspect.stdout).expect("fixture inspect output should be JSON");
    assert_eq!(inspect_result["status"], "passed");
    assert_eq!(inspect_result["entry"]["metadata"]["ratio"], 1.5);
    assert_eq!(inspect_result["entry"]["metadata"]["count"], -2);
    assert_eq!(inspect_result["entry"]["metadata"]["ordinalWidth"], 2);
    assert_eq!(inspect_result["entry"]["metadata"]["ordinal"], "01");

    let invalid_root = fixture_root("numeric-schema-invalid");
    copy_dir_recursive(&workspace_root, &invalid_root);
    let entry_path = invalid_root.join("measurements/reading.md");
    let entry = std::fs::read_to_string(&entry_path).unwrap();
    std::fs::write(entry_path, entry.replace("count: -2", "count: \"2\""))
        .expect("invalid fixture entry should be writable");
    let invalid_workspace = invalid_root
        .to_str()
        .expect("invalid fixture path should be valid UTF-8");

    let invalid_check = forma(&repository_root)
        .args(["--workspace", invalid_workspace, "check", "--json"])
        .output()
        .expect("invalid numeric schema fixture check should run");
    assert!(!invalid_check.status.success());
    let invalid_result: Value =
        serde_json::from_slice(&invalid_check.stdout).expect("invalid check output should be JSON");
    assert_eq!(invalid_result["status"], "failed");
    assert!(
        invalid_result["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|diagnostic| {
                diagnostic["code"] == "schema.type.invalid"
                    && diagnostic["location"]["field"] == "count"
            })
    );

    std::fs::remove_dir_all(invalid_root).unwrap();

    let invalid_width_root = fixture_root("numeric-schema-invalid-width");
    copy_dir_recursive(&workspace_root, &invalid_width_root);
    let entry_path = invalid_width_root.join("measurements/reading.md");
    let entry = std::fs::read_to_string(&entry_path).unwrap();
    std::fs::write(
        entry_path,
        entry.replace("ordinalWidth: 2", "ordinalWidth: \"2\""),
    )
    .expect("invalid ordinal width fixture should be writable");
    let invalid_width_workspace = invalid_width_root
        .to_str()
        .expect("invalid ordinal width fixture path should be valid UTF-8");

    let invalid_width_check = forma(&repository_root)
        .args(["--workspace", invalid_width_workspace, "check", "--json"])
        .output()
        .expect("invalid ordinal width fixture check should run");
    assert!(!invalid_width_check.status.success());
    let invalid_width_result: Value = serde_json::from_slice(&invalid_width_check.stdout)
        .expect("invalid ordinal width check output should be JSON");
    assert_eq!(invalid_width_result["status"], "failed");
    assert!(
        invalid_width_result["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|diagnostic| {
                diagnostic["code"] == "schema.type.invalid"
                    && diagnostic["location"]["field"] == "ordinalWidth"
            })
    );

    std::fs::remove_dir_all(invalid_width_root).unwrap();
}

#[test]
fn repository_check_json_reports_no_reference_regressions() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = forma(&root)
        .args(["check", "--json"])
        .output()
        .expect("forma check --json should run");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(r#""operation":"check"#));
    assert!(stdout.contains(r#""status":"passed"#));
    assert!(!stdout.contains(r#""code":"entryRef.unresolved"#));
    assert!(!stdout.contains(r#""code":"schema.entryRef.invalid"#));
}

#[test]
fn tools_schema_validate_checks_the_fde_structured_fixture() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let workspace = root.join("examples/fde-customer-project-workspace");
    let workspace = workspace
        .to_str()
        .expect("FDE example workspace path should be valid UTF-8");
    let cases = [
        (
            "engineering/fixture/config/staging.json",
            "engineering/fixture/schemas/config.schema.json",
        ),
        (
            "engineering/fixture/fixtures/staging-events.json",
            "engineering/fixture/schemas/events.schema.json",
        ),
    ];

    for (path, schema) in cases {
        let output = forma(&root)
            .args([
                "--workspace",
                workspace,
                "tools",
                "schema",
                "validate",
                path,
                "--schema",
                schema,
                "--json",
            ])
            .output()
            .expect("forma tools schema validate should run");

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stderr.is_empty());
        let result: Value = serde_json::from_slice(&output.stdout)
            .expect("schema validation output should be valid JSON");
        assert_eq!(result["operation"], "tools.schema.validate");
        assert_eq!(result["status"], "passed");
        assert_eq!(result["valid"], true);
        assert_eq!(result["documents"], 1);
        assert_eq!(result["validDocuments"], 1);
    }
}

#[test]
fn list_and_inspect_read_configured_task_like_metadata() {
    let root = fixture_root("generic-task-like-list-and-inspect");
    std::fs::create_dir_all(root.join(".forma/spaces/templates")).unwrap();
    std::fs::create_dir_all(root.join("knowledge/tasks")).unwrap();

    write_config(
        &root,
        r#"schemaVersion: 1

workspace:
  name: "Task Inventory"
  canonicalLanguage: "en"
  supportedLanguages:
    - "en"
  timezone: "UTC"

imports:
  - ".forma/spaces/*.md"
"#,
    );
    std::fs::write(
        root.join(".forma/spaces/tasks.md"),
        r#"---
schemaVersion: 1
kind: term
taxonomy: spaces
title: Tasks
include:
  - "knowledge/tasks/**/*.md"
create:
  directory: knowledge/tasks
  filename: "{{ input.slug }}.md"
  template: .forma/spaces/templates/task.md
  inputs:
    title:
      required: true
    slug:
      default: "{{ input.title }}"
      transform: slugify
conventions:
  titleField: title
  summaryField: summary
---

# Tasks
"#,
    )
    .unwrap();
    std::fs::write(
        root.join(".forma/spaces/templates/task.md"),
        "---\nkind: task\ntitle: \"{{ input.title }}\"\nsummary: \"\"\n---\n\n# {{ input.title }}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("knowledge/tasks/ship-cli.md"),
        r#"---
schemaVersion: 1
kind: task
title: Ship CLI
summary: Add CLI task inventory commands.
readiness: ready
priority: P0
owner: Alex Chen
owners:
  - Alex Chen
  - Mira
assignees:
  - Alex Chen
---

# Ship CLI
"#,
    )
    .unwrap();

    let list = forma(&root)
        .args(["list", "--space", "tasks", "--json"])
        .output()
        .expect("forma list --space tasks should run");

    assert!(
        list.status.success(),
        "{}",
        String::from_utf8_lossy(&list.stderr)
    );
    assert!(list.stderr.is_empty());
    let list_stdout = String::from_utf8_lossy(&list.stdout);
    assert!(list_stdout.contains(r#""operation":"list""#));
    assert!(list_stdout.contains(r#""id":"tasks""#));
    assert!(list_stdout.contains(r#""path":"knowledge/tasks/ship-cli.md""#));
    assert!(list_stdout.contains(r#""title":"Ship CLI""#));

    let inspect = forma(&root)
        .args(["inspect", "--space", "tasks", "ship-cli", "--json"])
        .output()
        .expect("forma inspect --space tasks should run");

    assert!(
        inspect.status.success(),
        "{}",
        String::from_utf8_lossy(&inspect.stderr)
    );
    assert!(inspect.stderr.is_empty());
    let inspect_stdout = String::from_utf8_lossy(&inspect.stdout);
    assert!(inspect_stdout.contains(r#""operation":"inspect""#));
    assert!(inspect_stdout.contains(r#""title":"Ship CLI""#));
    assert!(inspect_stdout.contains(r#""priority":"P0""#));
    assert!(inspect_stdout.contains(r#""owner":"Alex Chen""#));

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn view_render_cli_renders_configured_kanban_view() {
    let root = fixture_root("view-render-cli");
    std::fs::create_dir_all(root.join(".forma/spaces/templates")).unwrap();
    std::fs::create_dir_all(root.join(".forma/views")).unwrap();
    std::fs::create_dir_all(root.join("custom-views")).unwrap();
    std::fs::create_dir_all(root.join("unconfigured-views")).unwrap();
    std::fs::create_dir_all(root.join("content/tasks")).unwrap();

    write_config(
        &root,
        r#"schemaVersion: 1

workspace:
  name: "Generic View Workspace"
  canonicalLanguage: "en"
  supportedLanguages:
    - "en"
  timezone: "UTC"

imports:
  - ".forma/spaces/*.md"
  - ".forma/views/*.md"
  - "custom-views/*.md"
"#,
    );
    std::fs::write(
        root.join(".forma/spaces/work-items.md"),
        r#"---
schemaVersion: 1
kind: term
taxonomy: spaces
title: Work Items
include:
  - "content/tasks/**/*.md"
create:
  directory: content/tasks
  filename: "{{ input.slug }}.md"
  template: .forma/spaces/templates/work-item.md
  inputs:
    title:
      required: true
    slug:
      default: "{{ input.title }}"
      transform: slugify
conventions:
  titleField: title
  summaryField: summary
---

# Work Items
"#,
    )
    .unwrap();
    std::fs::write(
        root.join(".forma/spaces/templates/work-item.md"),
        "---\ntitle: \"{{ input.title }}\"\nsummary: \"\"\n---\n\n# {{ input.title }}\n",
    )
    .unwrap();
    std::fs::write(
        root.join(".forma/views/work-board.md"),
        r#"---
kind: view
mode: kanban
title: Work Board
source:
  type: pages
  taxonomy:
    spaces:
      - work-items
kanban:
  columns:
    - id: ready
      label: Ready
      query:
        all:
          - field: fields.readiness
            op: equals
            value: ready
---

# Work Board

<!-- forma:content -->
"#,
    )
    .unwrap();
    std::fs::copy(
        root.join(".forma/views/work-board.md"),
        root.join("custom-views/triage.md"),
    )
    .unwrap();
    std::fs::copy(
        root.join(".forma/views/work-board.md"),
        root.join("unconfigured-views/ignored.md"),
    )
    .unwrap();
    std::fs::write(
        root.join("content/tasks/alpha.md"),
        r#"---
title: Alpha
summary: Ready work.
readiness: ready
---

# Alpha
"#,
    )
    .unwrap();

    let output = forma(&root)
        .args(["view", "render", ".forma/views/work-board", "--json"])
        .output()
        .expect("forma view render --json should run");

    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(r#""operation":"view.render""#));
    assert!(stdout.contains(r#""path":".forma/views/work-board.md""#));
    assert!(stdout.contains(r#""kind":"kanban""#));
    assert!(stdout.contains(r#""path":"content/tasks/alpha.md""#));
    assert!(stdout.contains(r#""readiness":{"kind":"value","value":"ready"}"#));

    let all = forma(&root)
        .args(["view", "render", "--all", "--json"])
        .output()
        .expect("forma view render --all should run");

    assert!(
        all.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&all.stdout),
        String::from_utf8_lossy(&all.stderr)
    );
    assert!(all.stderr.is_empty());

    let all_result: Value = serde_json::from_slice(&all.stdout).unwrap();
    assert_eq!(all_result["operation"], "view.renderAll");
    assert_eq!(all_result["status"], "warning");
    assert_eq!(all_result["summary"]["warnings"], 2);
    assert_eq!(all_result["viewCount"], 2);
    let rendered_views = all_result["views"].as_array().unwrap();
    assert_eq!(rendered_views.len(), 2);
    assert!(
        rendered_views
            .iter()
            .all(|result| result["operation"] == "view.render")
    );
    let rendered_paths = rendered_views
        .iter()
        .map(|result| result["view"]["path"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert!(rendered_paths.contains(&".forma/views/work-board.md"));
    assert!(rendered_paths.contains(&"custom-views/triage.md"));

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn global_workspace_option_selects_operation_root() {
    let cwd = fixture_root("workspace-option-cwd");
    let workspace = fixture_root("workspace-option-root");
    std::fs::create_dir_all(&cwd).unwrap();
    std::fs::create_dir_all(&workspace).unwrap();
    copy_starter_workspace(&workspace);
    assert!(workspace.join(FORMA_CONFIG_PATH).is_file());
    assert!(!cwd.join(FORMA_CONFIG_PATH).exists());

    let create = forma(&cwd)
        .args([
            "--workspace",
            workspace.to_str().unwrap(),
            "create",
            "notes",
            "--input",
            "title=Workspace Root Note",
            "--json",
        ])
        .output()
        .expect("forma create --workspace should run");

    assert!(
        create.status.success(),
        "{}",
        String::from_utf8_lossy(&create.stderr)
    );
    assert!(workspace.join("notes/workspace-root-note.md").is_file());
    assert!(!cwd.join("notes/workspace-root-note.md").exists());

    let list = forma(&cwd)
        .args([
            "--workspace",
            workspace.to_str().unwrap(),
            "list",
            "--space",
            "notes",
            "--json",
        ])
        .output()
        .expect("forma list --workspace should run");

    assert!(list.status.success());
    assert!(
        String::from_utf8_lossy(&list.stdout).contains(r#""path":"notes/workspace-root-note.md""#)
    );

    std::fs::remove_dir_all(cwd).unwrap();
    std::fs::remove_dir_all(workspace).unwrap();
}

#[test]
fn create_renders_directory_and_filename_templates() {
    let root = fixture_root("create-directory-template-cli");
    std::fs::create_dir_all(&root).unwrap();
    copy_starter_workspace(&root);
    std::fs::write(
        root.join(".forma/spaces/notes.md"),
        r#"---
schemaVersion: 1
kind: term
taxonomy: spaces
title: Notes
display:
  order: 10
description: Notes
include:
  - "notes/**/*.md"
create:
  directory: "notes/{{ input.collection }}"
  filename: "{{ input.slug }}.md"
  template: ".forma/spaces/templates/note.md"
  inputs:
    title:
      required: true
    collection:
      required: true
      transform: slugify
    summary:
      default: ""
    slug:
      type: string
      default: "{{ input.title }}"
      transform: slugify
    createdAt:
      default: "{{ runtime.values.currentDateTime }}"
    updatedAt:
      default: "{{ runtime.values.currentDateTime }}"
conventions:
  titleField: fields.title
  summaryField: fields.summary
---

# Notes
"#,
    )
    .unwrap();

    let create = forma(&root)
        .args([
            "create",
            "notes",
            "--input",
            "title=Directory Template",
            "--input",
            "collection=Research Notes",
            "--json",
        ])
        .output()
        .expect("forma create should run");

    assert!(
        create.status.success(),
        "{}",
        String::from_utf8_lossy(&create.stderr)
    );
    let create_stdout = String::from_utf8_lossy(&create.stdout);
    assert!(create_stdout.contains(r#""path":"notes/research-notes/directory-template.md""#));
    assert!(
        root.join("notes/research-notes/directory-template.md")
            .is_file()
    );
    assert!(!root.join("notes/{{ input.collection }}").exists());

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn create_reports_path_conflicts_and_unknown_inputs_as_json_failures() {
    let root = fixture_root("starter-conflicts");
    std::fs::create_dir_all(&root).unwrap();
    copy_starter_workspace(&root);
    let first = forma(&root)
        .args(["create", "notes", "--input", "title=Duplicate"])
        .output()
        .unwrap();
    assert!(first.status.success());

    let conflict = forma(&root)
        .args(["create", "notes", "--input", "title=Duplicate", "--json"])
        .output()
        .unwrap();
    assert!(!conflict.status.success());
    let conflict_stdout = String::from_utf8_lossy(&conflict.stdout);
    assert!(conflict_stdout.contains(r#""status":"failed""#));
    assert!(conflict_stdout.contains(r#""code":"create.pathConflict""#));

    let unknown = forma(&root)
        .args(["create", "notes", "--input", "missing=value", "--json"])
        .output()
        .unwrap();
    assert!(!unknown.status.success());
    let unknown_stdout = String::from_utf8_lossy(&unknown.stdout);
    assert!(unknown_stdout.contains(r#""status":"failed""#));
    assert!(unknown_stdout.contains(r#""code":"operation.inputInvalid""#));

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn create_rejects_a_typed_default_that_violates_the_rendered_schema() {
    let root = fixture_root("create-invalid-default");
    copy_starter_workspace(&root);
    let path = root.join(".forma/spaces/notes.md");
    let config = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, config.replace("default: \"\"", "default: 42")).unwrap();
    for preview in [true, false] {
        let mut command = forma(&root);
        command.args(["create", "notes", "--input", "title=Probe", "--json"]);
        if preview {
            command.arg("--preview");
        }
        let output = command.output().unwrap();
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(!output.status.success(), "{result}");
        assert_eq!(result["diagnostics"][0]["code"], "schema.type.invalid");
        assert_eq!(result["diagnostics"][0]["path"], "notes/probe.md");
        if preview {
            assert_eq!(result["target"]["writable"], true);
            assert_eq!(result["content"]["frontmatter"]["summary"], 42);
        }
        assert!(!root.join("notes/probe.md").exists());
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn create_preview_and_dry_run_render_without_writing() {
    let root = fixture_root("create-preview");
    std::fs::create_dir_all(&root).unwrap();
    copy_starter_workspace(&root);

    let preview = forma(&root)
        .args([
            "create",
            "notes",
            "--input",
            "title=CLI Preview",
            "--preview",
            "--json",
        ])
        .output()
        .expect("forma create --preview should run");
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    let preview_stdout = String::from_utf8_lossy(&preview.stdout);
    assert!(preview_stdout.contains(r#""operation":"create.preview""#));
    assert!(preview_stdout.contains(r#""path":"notes/cli-preview.md""#));
    assert!(!root.join("notes/cli-preview.md").exists());

    let dry_run = forma(&root)
        .args([
            "create",
            "notes",
            "--input",
            "title=CLI Dry Run",
            "--dry-run",
            "--json",
        ])
        .output()
        .expect("forma create --dry-run should run");
    assert!(
        dry_run.status.success(),
        "{}",
        String::from_utf8_lossy(&dry_run.stderr)
    );
    assert!(String::from_utf8_lossy(&dry_run.stdout).contains(r#""operation":"create.preview""#));
    assert!(!root.join("notes/cli-dry-run.md").exists());

    std::fs::remove_dir_all(root).unwrap();
}

fn forma(root: &std::path::Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_forma"));
    command.current_dir(root);
    command
}

fn workspace_health_warning_fixture(name: &str) -> std::path::PathBuf {
    let root = fixture_root(name);
    std::fs::create_dir_all(root.join(".forma/spaces/templates")).unwrap();
    std::fs::create_dir_all(root.join("notes")).unwrap();

    write_config(
        &root,
        r#"schemaVersion: 1

workspace:
  name: "Workspace Health"
  canonicalLanguage: "en"
  supportedLanguages:
    - "en"
  timezone: "UTC"

imports:
  - ".forma/spaces/*.md"
"#,
    );
    std::fs::write(
        root.join(".forma/spaces/notes.md"),
        r#"---
schemaVersion: 1
kind: term
taxonomy: spaces
title: Notes
display:
  order: 10
description: Notes
include:
  - "notes/**/*.md"
create:
  directory: "notes"
  filename: "{{ input.slug }}.md"
  template: ".forma/spaces/templates/note.md"
  inputs:
    title:
      required: true
    summary:
      default: ""
    slug:
      type: string
      default: "{{ input.title }}"
      transform: slugify
conventions:
  titleField: fields.title
  summaryField: fields.summary
---

# Notes
"#,
    )
    .unwrap();
    std::fs::write(
        root.join(".forma/spaces/templates/note.md"),
        r#"---
schemaVersion: 1
kind: note
title: "{{ input.title }}"
summary: "{{ input.summary }}"
---

# {{ input.title }}
"#,
    )
    .unwrap();
    std::fs::write(
        root.join("notes/a.md"),
        "---\nschemaVersion: 1\nkind: note\ntitle: A\nsummary: \"\"\n---\n\n# A\n\nSee [[notes/missing.md]].\n",
    )
    .unwrap();

    root
}

fn fixture_root(name: &str) -> std::path::PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("forma-cli-{name}-{unique}"))
}

fn collect_files(root: &Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(directory).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

fn html_between<'a>(html: &'a str, start: &str, end: &str) -> &'a str {
    let value = html.split_once(start).unwrap().1;
    value.split_once(end).unwrap().0
}

fn html_attribute<'a>(html: &'a str, prefix: &str) -> &'a str {
    html.split_once(prefix)
        .unwrap()
        .1
        .split_once('"')
        .unwrap()
        .0
}

fn tree_digest(root: &Path) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for path in collect_files(root) {
        path.strip_prefix(root).unwrap().hash(&mut hasher);
        std::fs::read(path).unwrap().hash(&mut hasher);
    }
    hasher.finish()
}

#[test]
fn model_prepare_apply_and_create_are_a_real_cli_journey() {
    let root = fixture_root("guided-modeling-cli");
    let files = fixture_root("guided-modeling-inputs");
    std::fs::create_dir_all(&files).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_forma"))
            .arg("--workspace")
            .arg(&root)
            .args(args)
            .output()
            .unwrap()
    };
    assert!(
        run(&[
            "init",
            "--name",
            "Study",
            "--language",
            "en",
            "--timezone",
            "UTC"
        ])
        .status
        .success()
    );
    let choices = serde_json::json!({
        "outcome":"Compare observations", "taxonomyId":"collections", "groupId":"observations", "title":"Observations",
        "fields":{"method":{"kind":"text","label":"Method","required":false,"reason":"Compare methods"}},
        "viewColumns":["method"],
        "layout":{"taxonomyFile":".forma/collections.md","groupFile":".forma/spaces/observations.md","templateFile":"scaffolds/observation.md","viewFile":".forma/views/observations.md","contentDirectory":"records"}
    });
    let choice_file = files.join("choices.json");
    let plan_file = files.join("plan.json");
    std::fs::write(&choice_file, serde_json::to_vec(&choices).unwrap()).unwrap();
    let prepared = run(&[
        "model",
        "prepare",
        "--choices",
        choice_file.to_str().unwrap(),
        "--output",
        plan_file.to_str().unwrap(),
    ]);
    assert!(
        prepared.status.success(),
        "{}",
        String::from_utf8_lossy(&prepared.stderr)
    );
    assert!(!root.join(".forma/collections.md").exists());
    let plan: Value = serde_json::from_slice(&std::fs::read(&plan_file).unwrap()).unwrap();
    assert_eq!(plan["schemaVersion"], 2);
    assert!(plan.get("workspace").is_none());
    assert!(plan["workspaceId"].as_str().unwrap().starts_with("ws2-"));
    let stdout_plan = run(&[
        "model",
        "prepare",
        "--choices",
        choice_file.to_str().unwrap(),
    ]);
    assert!(stdout_plan.status.success());
    let serialized = String::from_utf8(stdout_plan.stdout).unwrap();
    assert!(!serialized.contains(std::fs::canonicalize(&root).unwrap().to_str().unwrap()));
    assert_eq!(serde_json::from_str::<Value>(&serialized).unwrap(), plan);
    let rejected = run(&[
        "model",
        "apply",
        "--plan",
        plan_file.to_str().unwrap(),
        "--confirm",
        "yes",
    ]);
    assert!(!rejected.status.success());
    assert!(!root.join(".forma/collections.md").exists());
    let applied = run(&[
        "model",
        "apply",
        "--plan",
        plan_file.to_str().unwrap(),
        "--confirm",
        plan["id"].as_str().unwrap(),
    ]);
    assert!(
        applied.status.success(),
        "{}",
        String::from_utf8_lossy(&applied.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&applied.stdout).unwrap()["status"],
        "applied"
    );
    assert!(
        run(&[
            "create",
            "observations",
            "--input",
            "title=First record",
            "--json"
        ])
        .status
        .success()
    );
    let inspected = run(&["inspect", "records/first-record.md", "--json"]);
    assert!(inspected.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&inspected.stdout).unwrap()["entry"]["metadata"]["title"],
        "First record"
    );
    let listed = run(&["list", "--space", "observations", "--json"]);
    assert_eq!(
        serde_json::from_slice::<Value>(&listed.stdout).unwrap()["entries"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(
        run(&["view", "render", ".forma/views/observations", "--json"])
            .status
            .success()
    );
    std::fs::remove_dir_all(root).unwrap();
    std::fs::remove_dir_all(files).unwrap();
}
