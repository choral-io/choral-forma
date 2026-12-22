---
scope: workspace
title: "{{ input.title }}"
summary: "{{ input.summary }}"
type: practice-guideline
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
sources: []
relatedTo: []
---

# {{ input.title }}

{{ input.summary }}

## Agent Skill

Use this guideline to assess a reviewed practice for a new project. Compare each project's environment and evidence, retain the failing case, and record why the practice still applies or needs adjustment.

Stop for human review before accepting or promoting the practice. Run `forma check --json` and verify the local references and revalidation result.
