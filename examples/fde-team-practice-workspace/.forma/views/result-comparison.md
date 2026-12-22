---
schemaVersion: 1
kind: view
title: Result Comparison
mode: table
display:
    order: 40
description: Compare source projects, environments and verification outcomes.
source:
    type: pages
    taxonomy:
        spaces: [verification]
table:
    columns:
        - field: fields.title
          label: Run
          link:
              target: entry
        - field: fields.projectRef
          label: Project
        - field: fields.environment
          label: Environment
        - field: fields.result
          label: Outcome
        - field: fields.exitStatus
          label: Exit status
        - field: fields.actual
          label: Recorded output
sort:
    - field: fields.projectKey
      direction: asc
    - field: source.path
      direction: asc
---

# Result Comparison

Compare the P-042 baseline with both P-051 runs. The counterexample explains why a fixed threshold cannot be reused across environments.

<!-- forma:content -->
