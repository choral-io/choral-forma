---
title: "{{ input.title }}"
summary: "{{ input.summary }}"
type: customer-source-index
status: "{{ input.status }}"
synthetic: "true"
engagementKey: ENG-SYN-001
customerKey: "{{ input.customerKey }}"
environment: unspecified
allowedShare: environment-class-only
relatedTo: []
---

# {{ input.title }}

{{ input.summary }}

## Customer index boundary

Keep only the minimum de-identified metadata needed for the project observation.
