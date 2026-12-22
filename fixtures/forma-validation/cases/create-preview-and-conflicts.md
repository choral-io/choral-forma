---
schemaVersion: 1
kind: validation-case
title: Create Preview and Conflicts
summary: Verify typed defaults, quoted titles, schema validation and an existing target without writing files.
status: active
priority: P1
area: workspace
surfaces: [CLI]
automation: partial
sampleRefs:
    - samples/workspace/workspace-config-inspection
viewPaths: []
operations: [config.summary, create.preview]
assertionIds: [CREATE-001, CREATE-002, CREATE-003]
tags: [templates, preview]
---

# Create Preview and Conflicts

## Steps

Inspect [[samples/workspace/workspace-config-inspection]]. Run both previews from the repository root using the CLI from this checkout.

```sh
cargo run -q -p forma-cli -- --workspace fixtures/forma-validation create cases --input title='Review "draft"' --preview --json
cargo run -q -p forma-cli -- --workspace fixtures/forma-validation create cases --input title='Create Preview and Conflicts' --preview --json
```

## Expected Results

- **CREATE-001:** The new target is writable. Its title preserves the quotes and `sampleRefs` is an empty list.
- **CREATE-002:** The existing case reports `create.pathConflict` with `target.conflict` true and `target.writable` false.
- **CREATE-003:** Neither preview changes a file. Inspect the returned source and compare the directory before and after both calls.

## Evidence and limits

`pnpm check:examples` checks template previews and conflict reporting. The Core tests cover non-empty reference lists and parity with an actual create in a temporary copy. A preview cannot reserve the target.
