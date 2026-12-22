# Choral Forma Getting Started Workspace

This workspace is a guided, copyable example for Choral Forma. It is designed to show how a team can organize notes, tasks, members, and guidelines with ordinary Markdown plus a single `.forma.md` entry point.

If this is your first time opening the getting-started workspace, begin with `notes/welcome-to-choral-forma.md` and `notes/getting-started.md`. They introduce the example and show where to start editing it for your own team.

The workspace keeps everything inspectable in the repository. Markdown files hold the content. `.forma.md` is the configuration entry point, and `.forma/` holds imported configuration for spaces, templates, views, and optional local files.

The example includes:

- `notes/`: guide pages that explain the product surfaces and workspace model;
- `notes/*.zh-hans.md`: Simplified Chinese variants discovered by the `entry-name.lang.md` convention;
- `tasks/`: example workflow items with ownership, review status, and dependencies;
- `members/`: example member pages referenced by tasks;
- `guidelines/`: generic operating guidance for running the workspace;
- `assets/markdown-hero.png`: an image used by the reader examples;
- `.forma.md`: the workspace configuration entry;
- `.forma/spaces/index.md`: the primary `spaces` taxonomy index page;
- `.forma/spaces/*.md`: term definitions for the configured spaces and their create flows;
- `.forma/spaces/templates/`: templates for creating new pages in the spaces taxonomy;
- `notes/.index.md` supplies the directory introduction and `notes/index.md` is an ordinary entry;
- `.forma/views/` contains eight views across list, table, kanban, graph, calendar and Gantt modes;
- `.forma/local/*.md`: optional machine-specific configuration loaded only because this getting-started workspace's `.forma.md` explicitly imports that pattern.

Serve it locally with:

```sh
cargo run -p forma-cli -- --workspace examples/getting-started-workspace serve
```

The getting-started workspace does not use a committed persistent index. The local service rebuilds its read model from the repository files.

The getting-started workspace declares `en` as the canonical language and `zh-Hans` as an additional supported language. Files such as `notes/getting-started.zh-hans.md` demonstrate the built-in `entry-name.lang.md` discovery rule: the localized file is a language variant of `notes/getting-started.md`, not a separate canonical page. File paths use lowercase language tags for portability; config values use canonical BCP 47 casing.

Workspace-level guidelines live in `.forma.md`. In this getting-started workspace, workspace operations and task selection are loaded together because Agents often need those procedures before they inspect a specific page. Individual spaces can still add more specific guidance when a rule truly applies only inside that space.

Included configuration nodes use their configuration path as identity; `kind` describes how the node behaves. All persisted configuration file references are workspace-relative POSIX paths resolved from the directory that contains `.forma.md`, regardless of the file that contains the reference.

## Try the workspace

Run these commands from the repository root. Use the CLI from this checkout so the template preserves quoted titles and list inputs.

```sh
cargo run -q -p forma-cli -- --workspace examples/getting-started-workspace config summary --sources --json
cargo run -q -p forma-cli -- --workspace examples/getting-started-workspace workspace explain tasks/add-team-notes.md --json
cargo run -q -p forma-cli -- --workspace examples/getting-started-workspace skills list --json
cargo run -q -p forma-cli -- --workspace examples/getting-started-workspace skills get getting-started-workspace-operations
cargo run -q -p forma-cli -- --workspace examples/getting-started-workspace view render --all --json
cargo run -q -p forma-cli -- --workspace examples/getting-started-workspace create tasks --input title='Review "launch" notes' --preview --json
```

In the preview, verify that `content.frontmatter.title` is `Review "launch" notes`, `owners` is an empty list and `dueDate` is absent. The released 0.3.0 CLI cannot render this template without the former mode setting. Use the same checkout's CLI when working with a copy.

Open [Saved Views](notes/saved-views.md) for the June 2026 sample schedule and [Create Pages](notes/create-pages.md) for the template and preview details. [Getting Started](notes/getting-started.md) covers local and static reading.

## Copying and publishing

`forma init` writes a minimal configuration and a CLI skill. Copy this example, including its dotfiles, if you want the configured groups and sample pages. Replace the synthetic records and check every reference before sharing.

Git ignores `.forma/local/` here. Forma imports `.forma/local/*.md` explicitly, so those files can change the effective workspace and static export. Keep secrets and private material outside configured inputs. Review the effective configuration and exported files before publishing.
