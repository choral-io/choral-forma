---
schemaVersion: 1
kind: view
title: Delivery Board
mode: kanban
display:
    order: 40
description: Delivery work grouped by the recorded task status.
source:
    type: pages
    taxonomy:
        spaces: [tasks]
kanban:
    card:
        titleField: fields.title
        subtitleFields: [fields.summary]
    columns:
        - id: draft
          label: Draft
          query:
              all:
                  - { field: fields.status, op: equals, value: draft }
        - id: doing
          label: In progress
          query:
              all:
                  - { field: fields.status, op: equals, value: doing }
        - id: blocked
          label: Blocked
          query:
              all:
                  - { field: fields.status, op: equals, value: blocked }
        - id: reviewing
          label: In review
          query:
              all:
                  - { field: fields.status, op: equals, value: reviewing }
        - id: done
          label: Done
          query:
              all:
                  - { field: fields.status, op: equals, value: done }
---

# Delivery Board

In the sample delivery, three tasks are complete and validation still needs human review. New tasks start in Draft. Use In progress for active work and Blocked for work that cannot proceed. See Work Items for the customer ask, investigation and decision alongside the delivery tasks.

<!-- forma:content -->
