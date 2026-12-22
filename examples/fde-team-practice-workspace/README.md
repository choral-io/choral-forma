# FDE Synthetic Team Practice Workspace

This is a runnable, synthetic example of a team practice workspace. It shows two de-identified project indexes, a comparison evidence card, a proposal, human review, a limited pattern, a guideline/template, and a revalidation record.

The directories are team conventions. Each stable record type has its own configured Forma content group, schema, create template, and partition guidance; Forma does not provide customer, project, evidence, pattern, or portfolio domain types. Read `guidelines/practice-partition-contracts.md` before routing a record. `portfolio-observation/` is not a built-in Forma portfolio.

`ENG-SYN-001` is a narrative scenario key only. This workspace contains no cross-workspace import or entry reference, original customer path, credential, synchronization, authorization, or automatic promotion.

## Read the evidence

Use Result Comparison to examine both environments, Practice Graph to follow the evidence into review, and Project Observation to inspect attention metadata.

## Create a guideline

Run this preview from the repository root using the CLI from this checkout. The title and filename can use Chinese. Supply a distinct `skillId` of 1–64 lowercase ASCII letters, digits or single interior hyphens and a non-empty `summary` of up to 1024 characters.

```sh
cargo run -q -p forma-cli -- --workspace examples/fde-team-practice-workspace create guidelines --input title='交付复核' \
  --input skillId=review-synthetic-delivery --input summary='Review local records before approval.' --preview --json
```

In a copy, inspect the preview, create the file and adapt the `## Agent Skill` section to the approved procedure. After review, add the returned path to `guidelines` in `.forma.md`. From the workspace root, verify `forma check --json`, `forma skills list --json` and `forma skills get review-synthetic-delivery`.

## Run

Run from the repository root with the current checkout's Forma CLI:

```sh
cargo run -q -p forma-cli -- --workspace examples/fde-team-practice-workspace config summary --sources --json
cargo run -q -p forma-cli -- --workspace examples/fde-team-practice-workspace check --json
cargo run -q -p forma-cli -- --workspace examples/fde-team-practice-workspace workspace health --json
cargo run -q -p forma-cli -- --workspace examples/fde-team-practice-workspace workspace explain projects/p-042.md --json
cargo run -q -p forma-cli -- --workspace examples/fde-team-practice-workspace inspect evidence-cards/acknowledgement-window-comparison.md --json
cargo run -q -p forma-cli -- --workspace examples/fde-team-practice-workspace view render .forma/views/evidence-review.md --json
```

To preview a revalidation, choose the local project explicitly. Check that the key and reference identify the same project before writing. A preview validates field shapes. Run `forma check --json` after editing to resolve the named project and customer references against their configured content groups.

```sh
cargo run -q -p forma-cli -- --workspace examples/fde-team-practice-workspace create revalidations \
  --input title='P-051 replay check' --input projectKey=P-051 --input projectRef=projects/p-051 --preview --json
```

Project observations also require a local customer reference and its key. Supply a unique source ID when adding a communication index.

The evidence card must resolve two local project references:

- `projects/p-042`
- `projects/p-051`

They intentionally differ: P-042 is a staging asynchronous-queue case where the 120-second profile passes; P-051 is a production-like burst/retry case where the naive profile fails and the adjusted profile requires a 90-second window plus replay protection.

The negative result is retained as evidence. The practice conclusion is the diagnostic sequence and its conditions, not a universal threshold.

## Agent workflow

1. Read the partition contract and distillation guideline.
2. Keep customer/project/source indexes separate from evidence cards and verification results.
3. Draft a proposal only from workspace-local evidence, then stop for human review.
4. Keep the accepted pattern, guideline, reusable template, and revalidation as separate records.

The workspace demonstrates team conventions and review boundaries; it does not provide cross-workspace imports, synchronization, authorization, automatic promotion, RBAC, or a built-in portfolio.
