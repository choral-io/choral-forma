# Minimal Forma Workspace

This example is the smallest committed Forma workspace. It shows one configured space, one create template, one saved view, and two connected Markdown entries.

Use this when you want to understand the bootstrap shape before adding richer spaces, schemas, views, or guidelines.

Run the CLI from this checkout at the repository root to preview the template and check the workspace.

```sh
cargo run -q -p forma-cli -- --workspace examples/minimal-workspace config summary --sources --json
cargo run -q -p forma-cli -- --workspace examples/minimal-workspace create notes --input title='First note' --preview --json
cargo run -q -p forma-cli -- --workspace examples/minimal-workspace check --json
cargo run -q -p forma-cli -- --workspace examples/minimal-workspace workspace health --json
```
