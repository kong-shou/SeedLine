# SeedLine — Agent Map

> AI onboarding quick-start map (**NOT** a bug changelog). Update incrementally when features, files, or key entry points change.

## Quick Lookup Table

| Feature / Module | File Path | Key Function / Entry | One-Line Summary |
| :--- | :--- | :--- | :--- |
| Project Overview | `README.md` | — | Human-facing overview: Imported existing project: SeedLine |
| Timeline Event Log | `.project-log/events.jsonl` | append-only JSONL | Immutable branching development history for `seedline` |
| Metadata Snapshot | `.project-log/meta.json` | JSON snapshot | Synced local mirror of project status and latest maintainer |

## Module Dependencies

- _Document core module boundaries and data flow here as modules are added._

## Engineering Constraints

- Never edit or delete historical lines in `.project-log/events.jsonl`; append a `correction` node referencing `ref_node_id` instead.
- Keep the Quick Lookup Table above accurate whenever files, features, or function locations change.
