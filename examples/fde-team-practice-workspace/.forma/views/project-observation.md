---
schemaVersion: 1
kind: view
title: Project Observation
mode: table
display:
    order: 20
description: Team-defined attention metadata for the observed projects.
source:
    type: pages
    taxonomy:
        spaces: [portfolio-observation]
table:
    columns:
        - field: fields.title
          label: Observation
          link:
              target: entry
        - field: fields.projectRefs
          label: Projects
        - field: fields.stage
          label: Stage
        - field: fields.ownerRole
          label: Owner role
        - field: fields.blockerClass
          label: Blocker
        - field: fields.lastHealthStatus
          label: Last check
sort:
    - field: fields.lastHealthStatus
      direction: asc
    - field: source.path
      direction: asc
---

# Project Observation

Follow the project references to inspect the underlying observations. This table keeps each shared observation in one row.

<!-- forma:content -->
