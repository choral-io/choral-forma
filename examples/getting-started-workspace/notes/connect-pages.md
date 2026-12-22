---
title: "Connect Pages"
summary: "Use Markdown links and wikilinks to create references, backlinks, and graph edges."
createdAt: "2026-06-03T18:00:00Z"
updatedAt: "2026-06-03T18:00:00Z"
---

# Connect Pages

Forma reads links from Markdown content and turns indexed pages into navigation, references, backlinks, and graph edges.

## Internal Links

Use standard Markdown links when you want editor-agnostic portability:

- [Getting Started](./getting-started.md)
- [Markdown Reader](./markdown-reader.md)
- [Workspace Operations](../guidelines/workspace-operations.md)

Use wikilinks when that is natural for your local content workflow:

- [[notes/welcome-to-choral-forma|Welcome to Choral Forma]]
- [[notes/saved-views|Saved Views]]
- [[tasks/review-getting-started-workspace|Review Getting Started Workspace]]
- [[guidelines/workspace-operations|Workspace Operations]]

## Backlinks

When another page links here, the page detail view can show it in the Backlinks section. This helps readers discover why a page matters.

## References in Fields

Open [[tasks/add-team-notes|Add Team Notes]]. Its prose links to the guide on organizing spaces. The `owners` list points to `members/sam-rivera` and `blockedBy` points to `tasks/review-getting-started-workspace`. The task schema uses named `entryRef` types to constrain those relationships. A link in a paragraph alone cannot assign an owner or create a dependency.

## Graph Views

Graph is a view mode, not a special global feature. This getting-started workspace includes `.forma/views/graph.md` for cross-space links and `.forma/views/guide.md` for guide-page links.
