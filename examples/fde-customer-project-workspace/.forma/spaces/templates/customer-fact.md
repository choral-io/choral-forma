---
title: "{{ input.title }}"
summary: "{{ input.summary }}"
type: customer-fact
status: "{{ input.status }}"
synthetic: "true"
engagementKey: ENG-SYN-001
customerKey: "{{ input.customerKey }}"
environment: unspecified
relatedTo: []
---

# {{ input.title }}

{{ input.summary }}

## Fact boundary

Record stable synthetic context only. Link to communication indexes instead of copying external content.
