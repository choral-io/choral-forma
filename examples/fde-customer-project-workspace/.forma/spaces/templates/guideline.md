---
scope: workspace
title: "{{ input.title }}"
summary: "{{ input.summary }}"
type: guideline
status: "{{ input.status }}"
synthetic: "true"
engagementKey: ENG-SYN-001
tags: []
skill:
    id: "{{ input.skillId }}"
    title: "{{ input.title }}"
    description: "{{ input.summary }}"
    projection: section
    order: 10
relatedTo: []
---

# {{ input.title }}

{{ input.summary }}

## Agent Skill

Use this guideline when reviewing local delivery evidence. Read the relevant customer facts and decision, then compare the verification commands and results with the approved scope. Keep external records as indexes.

Stop for human approval before contacting anyone, changing a decision or acting on a production system. Run `forma check --json` and verify that the linked records support the conclusion.
