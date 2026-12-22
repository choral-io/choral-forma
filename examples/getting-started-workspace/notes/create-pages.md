---
title: "Create Pages"
summary: "How term create inputs and templates describe new Markdown pages."
createdAt: "2026-06-03T18:00:00Z"
updatedAt: "2026-06-03T18:00:00Z"
---

# Create Pages

The WebApp reads the files. Use the CLI to preview a new task. Run this command from the repository root using the CLI from this checkout.

```sh
cargo run -q -p forma-cli -- --workspace examples/getting-started-workspace create tasks \
  --input title='Review "launch" notes' --input dueDate=2026-06-18 --preview --json
```

Look for `target.path`, `target.writable`, `target.conflict` and `content.frontmatter`. A successful preview shows `tasks/review-launch-notes.md`, status `todo` and the supplied date. It creates no files. In your own workspace, check the diagnostics and target before running the same command without `--preview`.

## How the template works

`.forma/spaces/tasks.md` declares the inputs. It derives a filename with `slugify`. Forma substitutes typed values in the YAML frontmatter of `.forma/spaces/templates/task.md` before serializing it. Quotes in the title remain part of the title. Omit `dueDate` to leave the field out.

```yaml
title: "{{ input.title }}"
owners: "{{ input.owners }}"
dueDate: "{{ input.dueDate }}"
```

The default `owners` value is an empty list. CLI `--input` values are strings, so leave list inputs at their defaults. Edit the list in Markdown to add member paths, then run `forma check --json` and `forma workspace health --json` from the workspace root. See [[guidelines/task-selection|Task Selection]] before assigning work.
