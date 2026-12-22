---
schemaVersion: 1
kind: view
title: Practice Graph
mode: graph
display:
    order: 50
description: Trace observations through comparison, human review and revalidation.
source:
    type: pages
    taxonomy:
        spaces: [projects, evidence-cards, verification, proposals, reviews, patterns, revalidations]
graph:
    presentation:
        nodes:
            colorBy:
                field: fields.type
    edges:
        - source: fields
          field: sourceProjects
          label: compares
        - source: fields
          field: results
          label: uses result
        - source: fields
          field: projectRef
          label: observes
        - source: fields
          field: sources
          label: cites
        - source: fields
          field: relatedTo
          label: relates to
---

# Practice Graph

Select the comparison card to see its two source projects. Follow the reviewed pattern to its revalidation and check the limits before reusing it.

<!-- forma:content -->
