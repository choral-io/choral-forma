---
id: cli.create
title: forma create
summary: Preview or create one entry from a configured content-group contract.
audience:
    - human
    - agent
surfaces:
    - docs
    - help
commands:
    - forma create
order: 35
---

# forma create

## Overview

`forma create <content-group-id>` resolves configured inputs, defaults, runtime values, output path, and template content before creating one entry.

Forma substitutes text in the Markdown body and preserves typed values in YAML frontmatter. A body-only template also works. Invalid template frontmatter blocks both preview and creation. See [Templates](../workspace/templates.md) for examples and migration guidance.

Use `--preview` to run the same planning path without creating directories or files. `--dry-run` is an alias for `--preview`.

```sh
forma create notes --input title="Sample entry" --preview --json
```

The preview returns:

- the resolved target path, content group, and template;
- `target.conflict` and `target.writable`;
- resolved inputs and their explicit/default sources;
- the rendered Markdown source, frontmatter, and body;
- Markdown and schema diagnostics.

`target.writable` records that the resolved path passed the preview's current workspace-boundary and conflict checks. Permissions or conflicts can still change. A writable target can have a failed preview because the top-level status also covers rendered content.

Creation repeats the same Markdown and schema checks before writing. Errors block creation even if you skipped the preview. Warnings alone allow creation. Use the preview to inspect the rendered content and all validation diagnostics.

## Agent Skill

Before an approved create operation, run the preview with the same content group and inputs. Show the resolved path and any diagnostics. Continue with the non-preview command only when the target is writable, validation is acceptable, and the human has authorized the write.

Preview is advisory: rerun it when relevant config, templates, runtime inputs, or the target path may have changed.
