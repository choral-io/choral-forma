---
schemaVersion: 1
kind: view
title: Investigation Graph
mode: graph
display:
    order: 60
description: Trace local evidence from the ask through the decision and verification.
source:
    type: pages
    taxonomy:
        spaces: [asks, issues, proposals, decisions, tasks, engineering, verifications, communications]
graph:
    presentation:
        nodes:
            colorBy:
                field: fields.type
    edges:
        - source: fields
          field: sources
          label: cites
        - source: fields
          field: relatedTo
          label: relates to
---

# Investigation Graph

Start with the delayed acknowledgement issue. Follow its sources and related records to find the decision and the tests that support it.

<!-- forma:content -->
