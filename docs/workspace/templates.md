---
id: workspace.templates
title: Templates
summary: Define create templates for new Markdown entries.
audience:
    - human
    - agent
surfaces:
    - docs
    - skill
order: 130
---

# Templates

## Overview

Templates are Markdown files referenced by a configured content group's `create.template` setting. `forma create` resolves `{{ input.<name> }}` placeholders from the group's declared `create.inputs`. You choose the input names.

## Reference

Reference a template from `create.template` in the content group config:

```yaml
create:
    directory: notes
    filename: "{{ input.slug }}.md"
    template: .forma/spaces/templates/note.md
    inputs:
        title:
            required: true
        slug:
            default: "{{ input.title }}"
            transform: slugify
```

A minimal template can define frontmatter and body content:

```markdown
---
title: "{{ input.title }}"
---

# {{ input.title }}
```

Create input defaults and templates can also read configured runtime values. For the `buildTime` value declared in [Runtime Values](configuration.md#runtime-values), an input default can use:

```yaml
create:
    inputs:
        createdAt:
            default: "{{ runtime.values.buildTime }}"
```

Define each referenced runtime name before using it; provider kinds do not automatically create variables with the same names.

For a schema field using a named type, inspect its declaration before choosing a default. [Schemas](schemas.md#named-types) explains the declaration; [Entry References](configuration.md#entry-references) defines the stored path for a reference or list of references.

## Rendering Rules

A template can contain just a Markdown body. Forma substitutes text once in the body, directory, and filename. For example, `# {{ input.title }}` works without frontmatter. The resulting document still needs to satisfy the group's schema.

Enclose YAML frontmatter between two `---` lines, starting on the first line of the template. The closing marker must start at the beginning of a line. An indented `---` inside a block scalar remains data. Invalid YAML, a non-mapping root or a dynamic key stops preview and creation. Forma reports the template path and writes no entry.

The YAML parser resolves scalar tags such as `!!str 123` and `!!int "4"` to the string `"123"` and the number `4` before substitution. A whole-value placeholder still takes the input's type, even with `!!str`. If the rendered frontmatter retains a tagged value such as `!private sample`, including inside a list or an input default, both preview and creation fail. Quoted text such as `"!private sample"` stays literal.

A leading `---` without a closing marker can be a Markdown thematic break. Forma skips blank lines and YAML comments, then checks the leading plain text of the first remaining line. Lists, blockquotes, indented code and link definitions remain body content. Colons inside links and inline code also remain part of the body. A mapping opener such as `title: Example`, `{title: Example}` or an explicit key like `? title` signals a missing closing marker.

Use `***` for a thematic break before ambiguous text such as `Note: read this` or when the body can contain another `---` line. If substituting body text would introduce frontmatter, Forma stops before writing.

Quote placeholders in YAML. A placeholder occupying a whole value preserves its type. For example, `owners: "{{ input.owners }}"` produces a list when the input is a list. A placeholder inside a longer string produces text. Quotes, line breaks and placeholder-like text in an input remain data and are never evaluated again.

If a declared optional input is absent and its placeholder occupies an entire mapping value, Forma omits the field. Explicit `null` stays `null` and may fail schema validation. Missing values inside text, sequence items or the Markdown body are errors.

## Migrating Existing Templates

The `create` mapping accepts only `directory`, `filename`, `template` and optional `inputs`. Remove `templateMode` from existing term files. Unknown fields cause a configuration error before preview or creation.

Quote YAML placeholders and move dynamic keys into values. Preview the generated fields with representative inputs. YAML serialization can change quoting and indentation and discards frontmatter comments. Existing entries stay unchanged.

Check the types of defaults and RPC inputs against the content group's schema. For example, if `summary` must be a string, use `default: "42"`. With `default: 42`, the whole-value placeholder `summary: "{{ input.summary }}"` produces a number. Preview reports the type error and creation stops before writing.

## Agent Skill

Keep templates small and aligned with the configured schema. Quote whole-value placeholders in YAML to preserve input types. Inspect the rendered source and diagnostics with `forma create <content-group-id> --preview --json`. For entry-reference defaults, inspect the named type and read `forma docs get workspace.configuration` before writing the template.
