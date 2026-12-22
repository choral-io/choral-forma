# Software Product R&D Workspace

This example shows a small software product team using Forma to keep research, product direction, architecture, design, delivery tasks, validation, releases, metrics, and experiments in ordinary Markdown.

The sample product is `Atlas Notes`, a fictional team workspace for organizing product research and release planning. It is intentionally generic: the structure should be useful for software product teams without copying Choral Forma's own project history.

Start here:

- `product/atlas-notes.md` for product direction.
- `research/pilot-planning-friction.md` for user evidence behind the release.
- `releases/planning-beta.md` for release scope.
- `tasks/` for delivery work and board status.
- `guidelines/` for how humans and Agents should maintain the workspace.

## Read the pilot schedule

Open **Views** and compare **Task Board**, **Delivery Timeline**, **Release Calendar** and **Release Scope**. The timeline shows five dated tasks, two explicit dependencies and one unscheduled backlog item. The calendar shows the July 15, 2026 beta. All dates belong to the fictional plan. Changing a date does not move a card or approve a release.

From the repository root, use this checkout's CLI to preview a release and verify the workspace.

```sh
cargo run -q -p forma-cli -- --workspace examples/software-product-rd-workspace config summary --sources --json
cargo run -q -p forma-cli -- --workspace examples/software-product-rd-workspace view render --all --json
cargo run -q -p forma-cli -- --workspace examples/software-product-rd-workspace create releases --input title='Next pilot' --input date=2026-08-12 --preview --json
cargo run -q -p forma-cli -- --workspace examples/software-product-rd-workspace check --json
cargo run -q -p forma-cli -- --workspace examples/software-product-rd-workspace workspace health --json
```

This template is not a full project-management system. It keeps the first copyable version small so teams can add spaces and fields only after they have repeated evidence that they need them.
