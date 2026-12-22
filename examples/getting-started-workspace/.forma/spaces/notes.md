---
schemaVersion: 1
kind: term
taxonomy: spaces
title: Notes
display:
  order: 10
  icon: book-open
  color: "#2563EB"
description: Guides, feature demos, and getting-started knowledge pages.
schema:
  type: object
  fields:
    title:
      type: string
    summary:
      type: string
    createdAt:
      type: string
    updatedAt:
      type: string
include:
  - "notes/**/*.md"
create:
  directory: "notes"
  filename: "{{ input.slug }}.md"
  template: ".forma/spaces/templates/note.md"
  templateMode: structuredMarkdown
  inputs:
    title:
      required: true
    summary:
      default: ""
    slug:
      type: string
      default: "{{ input.title }}"
      transform: slugify
    createdAt:
      default: "{{ runtime.values.currentDateTime }}"
    updatedAt:
      default: "{{ runtime.values.currentDateTime }}"
conventions:
  titleField: fields.title
  summaryField: fields.summary
  createdAtField: fields.createdAt
  updatedAtField: fields.updatedAt
---

# Notes

Guides, feature demos, and getting-started knowledge pages.

<!-- forma:content -->
