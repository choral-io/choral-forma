---
schemaVersion: 1
kind: view
title: Delivery Timeline
mode: gantt
display:
  order: 60
description: Planned work intervals and dependencies for the pilot.
source:
  type: pages
  taxonomy:
    spaces: [tasks]
gantt:
  start:
    field: fields.startDate
  end:
    field: fields.endDate
  dependencies:
    field: fields.blockedBy
    relation: finishToStart
  presentation:
    rows:
      colorBy:
        field: fields.status
---

# Delivery Timeline

Follow the readiness report into the scope review. Dates are inclusive. Feedback intake remains unscheduled until refinement. The Task Board shows current status and readiness separately from this plan.

<!-- forma:content -->
