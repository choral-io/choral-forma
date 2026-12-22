---
schemaVersion: 1
kind: validation-sample
title: Workspace Configuration Inspection
summary: Stable record for checking resolved imports, taxonomies, spaces, schemas, templates, guidelines, and views.
stage: review
priority: P1
area: workspace
owner: "Taylor Brooks"
reviewer: "Riley Kumar"
longValue: "forma://config.summary?imports=spaces-and-views&taxonomies=spaces-and-areas&diagnostics=zero"
tags:
    - config
    - cli
    - schema
relatedSamples:
    - "samples/workspace/healthy-workspace-baseline"
---

# Workspace Configuration Inspection

Run:

```sh
forma config summary --sources --json
forma view render --all --json
```

The resolved model should contain two taxonomies, two content spaces, six views (two tables, a board, a graph, a calendar and a Gantt timeline), two templates, one guideline, and the named types used by Case and Sample schemas.

Continue with [[samples/workspace/healthy-workspace-baseline]].
