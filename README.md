# Choral Forma

![Forma — Files-first Markdown workspace](assets/brand/forma-banner.svg)

Choral Forma is an early-stage exploration of a lightweight, editor-independent Markdown content workspace.

The project is files-first: product direction, reusable concepts, decisions, planning, and delivery workflow live in repository Markdown while the application reads and writes explicit Markdown files and schemas. The long-term product direction is to keep Markdown files and explicit schemas as the source of truth, rather than hiding workspace content in a proprietary store.

The current `knowledge/` directory is this repository's project content workspace. It guides Choral Forma project development, planning, and delivery; it is not the same thing as a generic future user workspace, and operational guidance is now managed through Forma and `forma-cli`.

Product-facing Forma docs, examples, UI copy, and CLI guidance should default to neutral terms such as workspace, content, entry, space, view, template, schema, and guideline. Terms like `knowledge`, `task`, `member`, or `project` describe this repository's dogfooding workspace or an example configuration, not Forma built-ins.

## Current Status

This repository is in P0 Public Preview stabilization. It is source-visible for early evaluation and installation, but it is not a production release. Public issue tracking is open for preview feedback; external pull requests are not accepted during Public Preview.

It contains:

- A repository-backed project workspace under `knowledge/`.
- Configured space schemas for product, concepts, decisions, planning, tasks, members, and workspace material.
- A project-local Forma CLI Agent skill with canonical source under `skills/` and an installed Agent entrypoint under `.agents/skills/`.
- Editor integration for VS Code, Zed, and the read-only Forma WebApp.
- A Rust workspace for the `forma` binary under `crates/`.
- A pnpm web workspace for the local read-only WebApp under `packages/`.
- Project tool versions declared through `package.json` and `rust-toolchain.toml`, with mise tasks for Rust and web checks.

The current application code implements the P0 read, inspect, check, render, serve, create, resource-preview, reference-navigation, and read-only WebApp surfaces. It is available for Public Preview feedback, not as a production release.

## WebApp React Compiler

The WebApp uses the native React Compiler through `@vitejs/plugin-react` and the development-only `oxc-transform-react` dependency. RPC and static builds share the compiler configuration in `packages/webapp/vite.config.mjs`. This replaces the Babel compiler pipeline; the native compiler path is still marked experimental upstream, so upgrades require both builds and representative browser checks. `packages/webapp/scripts/react-compiler.test.mjs` verifies that each mode actually emits memoization code.

Use `compiler: false` in that configuration to disable it globally, or a function-level `"use no memo"` directive for a specific compatibility issue. Update the enabled-compiler regression expectations when deliberately disabling it. Application correctness must not depend on memoization; do not remove existing manual memoization without checking its semantics.

## Repository Layout

- `knowledge/`: shared project content, planning records, task records, and repository operating guidance.
- `knowledge/product/`: product direction and user-facing behavior.
- `knowledge/concepts/`: reusable vocabulary and domain concepts.
- `knowledge/planning/`: planning notes and board-related knowledge.
- `knowledge/tasks/`: task items and task-related templates.
- `crates/forma-core/`: Rust core engine for config, schema, parsing, indexing, diagnostics, rendering, create flows, and workspace file operations.
- `crates/forma-rpc/`: shared operation dispatcher and minimal JSON-RPC 2.0 adapter model.
- `crates/forma-cli/`: Rust `forma` binary, CLI handlers, local HTTP server, and embedded WebApp asset serving.
- `packages/shared/`: shared TypeScript RPC client and operation result types.
- `packages/webapp/`: Vite React read-only Forma WebApp for browsing configured workspaces.
- `examples/`: committed example Forma workspaces for learning, demos, and copyable templates.
- `skills/`: canonical project-local Agent skill sources that follow the skills.sh-style `skills/<name>/SKILL.md` layout.
- `.agents/skills/`: installed Agent runtime entrypoints aligned with the canonical skill sources.
- `.claude/skills`: symlink to `.agents/skills` for Claude Code compatibility.
- `AGENTS.md`: repository instructions for AI agents.
- `CLAUDE.md`: symlink to `AGENTS.md` for Claude Code compatibility.
- `mise.toml`: project tool and task configuration.

## Getting Started

Install the configured tools with mise:

```sh
mise install
```

Mise is a convenience path, not a hard requirement. The project version sources are `.node-version` for the exact Node.js release, `package.json` for the supported Node.js range and exact pnpm release, and `rust-toolchain.toml` plus `Cargo.toml` for Rust.

Check non-Rust files:

```sh
mise run check:pnpm
```

Format non-Rust files:

```sh
mise run format:pnpm
```

Install JavaScript dependencies:

```sh
pnpm install
```

Run Rust checks and tests:

```sh
mise run check:rust
mise run test:rust
```

Build the pnpm workspace:

```sh
mise run build:pnpm
```

Run all checks:

```sh
mise exec -- rustup toolchain install 1.90.0 --profile minimal --target wasm32-wasip2
mise run check
```

Install the Rust 1.90.0 toolchain once for the [Zed registry build check](extensions/zed/README.md#build-check).

## Run Example Workspaces

Example workspaces are separate from this repository's `knowledge/` project workspace:

- `examples/minimal-workspace/` is the smallest committed workspace shape.
- `examples/getting-started-workspace/` is the guided product demo and reader/view fixture.
- `examples/software-product-rd-workspace/` is a copyable software product R&D team template.
- `examples/fde-customer-project-workspace/` is a runnable synthetic single-customer FDE project with an ordinary engineering fixture.
- `examples/fde-team-practice-workspace/` is a runnable synthetic practice workspace with two de-identified project sources, a counterexample, and revalidation.

The FDE examples also show team-defined partition contracts: each stable record type has an explicit content group, schema, create template, and Agent-facing guidance. See each workspace's `guidelines/*partition-contracts.md`; these are example conventions, not Forma domain types.

These templates require a CLI that renders YAML values by default. The released 0.3.0 CLI uses text substitution when the template mode is omitted. It can reject list inputs or generate invalid YAML for quoted titles. Use the CLI built from the same checkout for these examples, including any copies. To check an installed CLI, run the [Getting Started preview](examples/getting-started-workspace/README.md#try-the-workspace) with that binary and verify the quoted title and list fields.

Check the example workspaces from the repository root.

```sh
cargo build --locked --bin forma
target/debug/forma --workspace examples/minimal-workspace check --json
target/debug/forma --workspace examples/getting-started-workspace check --json
target/debug/forma --workspace examples/software-product-rd-workspace check --json
target/debug/forma --workspace examples/fde-customer-project-workspace check --json
target/debug/forma --workspace examples/fde-team-practice-workspace check --json
```

The example-workspace gate discovers every committed `examples/*` workspace with a `.forma.md` entry point and checks its Forma configuration, content, and health. It also runs the additional engineering fixture and boundary contracts for the FDE examples:

```sh
pnpm --filter @choral-forma/webapp build
cargo build --locked --bin forma
pnpm check:examples -- --forma-bin target/debug/forma
```

The gate runs `config summary --sources`, `check`, `workspace health` and `view render --all`. It previews creates with English, Chinese, quoted and multiline inputs, then builds every example at `/preview` and checks internal links, fragments, resources and representative sitemap entries. A dedicated browser suite also exercises Getting Started in the WebApp and static reader.

The FDE checks cover partition contracts, workspace-local references and sensitive data. They register generated guidelines in temporary copies, compare each task with its board column and reject references to the wrong content group. The checks compare the documented commands, results and rendered evidence with the three synthetic regression profiles. Each export excludes the other workspace's overview and the unreferenced engineering fixture files.

The same command verifies two internal workspaces. [Forma Validation](fixtures/forma-validation/samples/workspace/healthy-workspace-baseline.md) keeps standalone Markdown samples with a known set of health warnings. [Temporal Views](fixtures/temporal-views/README.md) deliberately returns errors for some operations. The gate compares diagnostic codes, affected paths and severities for each operation.

After the builds above, run the Getting Started browser check locally with `pnpm exec playwright install chromium --no-shell` and `pnpm test:browser:getting-started`. The Playwright report and failure evidence are under `dist/getting-started-browser/`.

Run `pnpm test:browser:reader` with the same Chromium installation to check the Reader probes independently. Its report and failure evidence are under `dist/reader-browser/`.

Serve the read-only WebApp and RPC backend from an example workspace:

```sh
cargo run -p forma-cli -- --workspace examples/getting-started-workspace serve
```

Then open the printed local URL in a browser. Release builds embed the WebApp assets in the `forma` binary; development builds may show the embedded asset placeholder until `packages/webapp` has been built.

## Start An Empty Workspace

Use `forma init` in an empty or ordinary project directory to create the minimal Forma bootstrap:

```sh
forma init --name "Acme Workspace"
```

The command writes only `.forma.md` and `.agents/skills/forma-cli/SKILL.md`, and refuses to overwrite existing bootstrap files. It does not copy example workspace content, create default spaces, edit `AGENTS.md`, or generate canonical `skills/` sources.

After initialization, use the embedded Agent guide and checks:

```sh
forma skills get forma-cli-core
forma check --json
forma docs list
```

## Installing Forma

The versioned examples below target the `v0.3.0` release. Use them once that tag is published. Until then, install a version listed in [GitHub Releases](https://github.com/choral-io/choral-forma/releases) or build the candidate from source.

P0 releases are distributed as GitHub Release artifacts. Release builds embed the built WebApp assets into the Rust binary, so end users do not need Node.js, pnpm, Vite, or another frontend runtime to run `forma serve`.

The release workflow builds standalone `forma` archives for:

- `forma-linux-arm64.tar.gz`;
- `forma-linux-x64.tar.gz`;
- `forma-macos-arm64.tar.gz`;
- `forma-macos-x64.tar.gz`;
- `forma-windows-x64.zip`.

Each artifact is paired with a `.sha256` checksum file.

Linux GNU release archives and editor-managed Linux binaries are built against a fixed Debian 11/glibc 2.31 baseline and are expected to run on hosts with glibc 2.31 or newer. Linux musl/Alpine is not supported by these prebuilt assets. On an older-glibc host, build Forma locally against that host or configure an editor integration with a host-compatible `forma.path` binary.

The same Release also publishes editor-managed single-binary assets and checksums:

- `forma-linux-arm64`;
- `forma-linux-x64`;
- `forma-macos-arm64`;
- `forma-macos-x64`;
- `forma-windows-x64.exe`.

These assets let editor extensions acquire the exact coordinated Forma version without unpacking an archive. They are installed only after user confirmation and do not replace the archive-based install scripts or mise workflow.

### Install Scripts

Unix-like systems:

```sh
curl -fsSL https://raw.githubusercontent.com/choral-io/choral-forma/main/install.sh | sh -s -- v0.3.0
```

Windows PowerShell:

```powershell
& ([scriptblock]::Create((iwr https://raw.githubusercontent.com/choral-io/choral-forma/main/install.ps1 -UseBasicParsing).Content)) -Version v0.3.0
```

During Public Preview, install a pinned release tag so the CLI and editor extensions remain on the same coordinated version. Update the tag in these examples before publishing each preview release.

On Windows, the installer defaults to `%USERPROFILE%\.local\bin`, adds that directory to the User PATH, and updates the current PowerShell session so `forma` is immediately available. Set `FORMA_INSTALL_DIR` or pass `-InstallDir` to override the install directory; pass `-NoModifyPath` when PATH is managed separately.

The official install scripts keep the steady-state installation single-file: the install directory receives only the `forma` executable.

To check for the newest published release without changing the executable:

```sh
forma self-update --check
```

To update after interactive confirmation, or to select an exact release:

```sh
forma self-update
forma self-update 0.3.0
```

Use `--yes` only after a noninteractive workflow has obtained approval. Same-version replacement additionally requires `--reinstall`; installing an older exact version additionally requires `--allow-downgrade`. Explicit invocation and confirmation authorize Forma to replace the running executable. If mise, WinGet, an editor, or another package manager manages the installation, prefer that manager's update lifecycle instead.

### mise GitHub Backend

Forma release assets are also intended to work with mise's GitHub backend:

```sh
# Installing from GitHub Releases requires internet access. If the current
# environment is sandboxed without network access, run these install steps
# outside the sandbox, then use the installed shim from sandboxed sessions.
mise use github:choral-io/choral-forma@0.3.0
mise install github:choral-io/choral-forma@0.3.0
forma --version
```

A project or user config can declare the same tool:

```toml
[tools]
"github:choral-io/choral-forma" = "0.3.0"
```

Mise normally autodetects the matching GitHub Release asset from OS and architecture. During Public Preview, pin the release version to preserve the coordinated CLI and editor-extension contract. GitHub release tags use the `v0.3.0` form, while mise normalizes the GitHub backend tool version to `0.3.0`. If autodetection is not enough for a team's environment, add platform-specific `asset_pattern` values as described in the [mise GitHub backend documentation](https://mise.jdx.dev/dev-tools/backends/github.html).

After installation, verify that the CLI is available:

```sh
forma --version
```

## CI And Release Baseline

GitHub Actions runs four baseline check jobs:

- workspace Markdown formatting;
- Web package type checks and builds;
- VS Code extension checks, Extension Host tests, and packaged VSIX smoke tests;
- Rust formatting, checks, and tests after building embedded WebApp assets.

### Preparing An Aligned Release Version

The Rust workspace version in `Cargo.toml` is the canonical Forma release version. Use the version task to synchronize the VS Code extension manifest, current install examples, and `Cargo.lock`:

```sh
mise run version:set -- <next-version> --dry-run
mise run version:set -- <next-version>
```

The task does not create release content, commits, tags, or GitHub releases. Add the matching VS Code extension Changelog entry and `knowledge/releases/forma-v<next-version>.md` release record, then run:

```sh
mise run version:check
mise run version:check -- v<next-version>
```

The tag form is only required when validating a release tag. CI and the Release workflow call the same read-only checker.

## Working With Project Content

Use the local Forma config as the active project workspace context:

- `cargo run -q -p forma-cli -- config summary --sources --json`
- `cargo run -q -p forma-cli -- workspace health --json`
- `cargo run -q -p forma-cli -- list --space tasks --json`
- `cargo run -q -p forma-cli -- inspect <path> --json`
- `cargo run -q -p forma-cli -- workspace explain <path> --json`
- `cargo run -q -p forma-cli -- inspect --space tasks <entry-id> --json`
- `cargo run -q -p forma-cli -- view render .forma/views/task-board --json`

For project context, start from the configured Forma workspace: product direction in [knowledge/product/product-direction.md](knowledge/product/product-direction.md), current release candidate state in [knowledge/releases/forma-v0.3.0.md](knowledge/releases/forma-v0.3.0.md), and current delivery state through `cargo run -q -p forma-cli -- view render .forma/views/task-board --json`. Keep durable project facts in `knowledge/` and keep local personal notes and Agent runtime state out of git.

## Commit Messages

Commit messages must start with a type-enum prefix such as `chore:`, `docs:`, `feat:`, `fix:`, `refactor:`, or `test:`.
