---
id: cli.check
title: forma check
summary: Validate the current workspace.
audience:
    - human
    - agent
surfaces:
    - docs
    - help
commands:
    - forma check
order: 40
---

# forma check

## Overview

`forma check --json` validates configuration, indexed pages, schemas, and diagnostics without writing hidden state.

Run `forma check` after upgrading Forma and before creating entries or publishing a workspace. The check uses the effective configuration, including imported files.

- **Configuration.** Check the workspace timezone, runtime provider declarations and configuration schema versions. When an import changes the provider kind, Forma ignores an inherited transform that the new provider cannot use. An explicit unsupported transform still fails the check. The check does not run providers or read user Git settings.
- **Views.** Use workspace-relative POSIX globs in `source.include` and `source.exclude`. Put `source` on the view itself. A misplaced `query.source` can silently broaden the result. Forma checks modes, filters, content markers, table columns, sort fields and graph edge intents. A view may omit the content marker or select zero pages. Ordinary filters and table columns can read undeclared frontmatter. Calendar, Gantt and graph reference bindings need a compatible schema in a content group that the filters can select.
- **Creation.** Check configured Markdown templates, placeholders, statically known schema values and target paths. Warnings identify fixed references that cannot be resolved in the current index and paths that cannot produce a unique entry in the intended group. Forma follows known path fragments through input defaults. It can detect incompatible directories and extensions, conflicts with imported configuration paths and filenames reserved for language variants. Verify input-dependent cases in preview.
- **Dates.** Check calendar validity for fields declared as `date` in indexed entries and statically known template values. A date-shaped string in an ordinary text field is allowed.

Errors make the command exit unsuccessfully. Warnings allow a successful exit. Review warnings about unsupported configuration versions, schema bindings, ineffective columns, sorts and edge rules, impossible dates, references and target membership before writing. For example, use `entry.path` to sort by page path. The renderer ignores `source.path`.

Use `forma create <content-group-id> --preview --json` with representative inputs to verify substitutions, permissions and conflicts. Use `forma view render --all --json` to inspect the actual results and data-dependent diagnostics. The static check does not invent input values or render every view.

## CLI Help

Use `forma check --json` to validate the current workspace after changing config, templates, schemas, guidelines, or Markdown content.

## Agent Skill

Run this after changing `.forma.md`, config nodes, templates, or shared Markdown content.
