---
schemaVersion: 1
kind: validation-case
title: Directory Links and Publication
summary: Compare directory and document routes, references, fragments and published resource bytes.
status: active
priority: P0
area: reader
surfaces: [Reader, Static HTML]
automation: partial
sampleRefs:
    - samples/workspace/export/index
    - samples/workspace/export/record.json
    - samples/reader/reference-target
viewPaths: []
operations: [inspect, serve, site.build]
assertionIds: [EXPORT-001, EXPORT-002, EXPORT-003, EXPORT-004]
tags: [directory, links, publication]
---

# Directory Links and Publication

## Steps

1. Open the [directory](../samples/workspace/export/#before-the-listing) and its [ordinary index](../samples/workspace/export/index.md#entry-links). Copy both paths.
2. Follow the internal fragment and check Related documents on the target. Inspect the external link without visiting it.
3. Build the site at `/preview`. Repeat without JavaScript, then compare the JSON download with the source bytes.

## Expected Results

- **EXPORT-001:** The introduction surrounds the listing. The copied paths distinguish the directory and `index.md`. The reserved `.index.md` has no document route.
- **EXPORT-002:** `inspect` reports body and field references to [[samples/reader/reference-target]]. The static related documents list has one outgoing relationship to that target and one reciprocal backlink. The protocol-relative link remains external.
- **EXPORT-003:** The description keeps its `.json.md` route. The explicit raw URL points to a byte-identical JSON resource.
- **EXPORT-004:** Local paths include the deployment prefix exactly once and heading links have matching targets in the initial HTML.

## Evidence and limits

`pnpm check:examples` checks the static files and references. The Getting Started browser suite exercises the copy controls and listing order with the real reader. Verify this sample's clipboard values and related documents manually when changing the reader.
