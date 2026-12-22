---
schemaVersion: 1
kind: view
title: Profile Results
mode: table
display:
    order: 50
description: Compare the three synthetic runs with the overall verdict.
source:
    type: pages
    taxonomy:
        spaces: [verifications]
table:
    columns:
        - field: fields.title
          label: Verification
          link:
              target: entry
        - field: fields.result
          label: Result
        - field: fields.exitStatus
          label: Exit status
        - field: fields.summary
          label: Evidence
sort:
    - field: source.path
      direction: asc
---

# Profile Results

Compare the staging result with both production-like runs. The naive profile should fail two cases. The adjusted profile needs both a shorter window and replay protection.

<!-- forma:content -->
