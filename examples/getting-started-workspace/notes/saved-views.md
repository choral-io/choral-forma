---
title: "Saved Views"
summary: "Saved views project the same Markdown workspace as lists, tables, boards, graphs, calendars and timelines."
createdAt: "2026-06-03T18:00:00Z"
updatedAt: "2026-06-03T18:00:00Z"
---

# Saved Views

Saved views live in `.forma/views/` by convention and are included from `.forma.md`. They are Markdown configuration nodes: frontmatter defines the view and the body can place the generated projection with `<!-- forma:content -->`.

Ordinary views use `source.type: pages`, which means they project recognized pages rather than raw workspace files. Taxonomy filters use list values, so a view scoped to guide notes uses `spaces: [notes]` even when it selects only one term. View fields use explicit runtime paths such as `fields.title`, `fields.updatedAt`, and `fields.status`; create templates keep their separate `input.*` namespace.

## Included Views

| View          | File                       | Mode     | What it demonstrates             |
| ------------- | -------------------------- | -------- | -------------------------------- |
| Graph         | `.forma/views/graph.md`    | graph    | Cross-space link relationships   |
| Guide         | `.forma/views/guide.md`    | graph    | Space-scoped guide relationships |
| Notes         | `.forma/views/notes.md`    | table    | Structured page inventory        |
| Recent        | `.forma/views/recent.md`   | list     | Ordered workspace reading queue  |
| Tasks         | `.forma/views/tasks.md`    | kanban   | Lightweight work tracking        |
| Members       | `.forma/views/members.md`  | table    | Ownership and responsibility     |
| Task Calendar | `.forma/views/calendar.md` | calendar | Tasks grouped by due date        |
| Task Timeline | `.forma/views/gantt.md`    | gantt    | Due dates and predecessors       |

## Follow One Task

Open [[tasks/add-team-notes|Add Team Notes]] in **Tasks**. Its status puts it in the blocked column. In **Task Calendar**, select June 2026 and look for June 12. **Task Timeline** draws a single day for its due date and uses `blockedBy` to connect its predecessor. The timeline records the dependency without computing a schedule.

Six of the seven tasks have dates. Find [[tasks/validate-editor-link-navigation|Validate Editor Link Navigation]] in the unscheduled list. The local reader offers the interactive calendar and timeline. The static HTML includes the agenda and complete timeline list even with JavaScript disabled.

## When To Use Views

Use views when a reader needs a repeatable projection over the same repository content. The source files do not move; the view decides how to browse them.

For example, [[tasks/add-team-notes|Add Team Notes]] appears as a Markdown file in the Tasks space, as a card in the kanban view, and as a recent item when it changes.
