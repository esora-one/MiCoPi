# MiCoPi Flow

A Session owns one mind map alongside its Paint document. A topic is inert
Unicode text. Editing a map does not draw pixels, run a workflow, interpret
links or write the Markdown source.

## Actions and public state

[Run the example](../examples/automation/flow.jsonl) from a checkout. Choose
a fresh output name if you already have a copy of the example.

```powershell
New-Item -ItemType Directory -Force target/example-output | Out-Null
.\dist\micopi-cli.exe run examples/automation/flow.jsonl
```

Use one JSONL run, MCP session or [attached desktop](suite.md) for a sequence.
Separate standalone CLI processes each start with a fresh map. The same
registry provides action nodes, schemas and the `workbench.flow` resource
through `context.read`. Query `flow.state` before editing a shared map.

| Action | Arguments and effect |
| --- | --- |
| `flow.state` | Read the entire tree and the summary returned by all edits. |
| `flow.new` | Start with one central topic. Optional `text` creates an unsaved named root. |
| `flow.open` | Replace the map from a validated `.micoflow` file at `path`. |
| `flow.import` | Build an unsaved map from UTF-8 `markdown` text. One top-level heading becomes the root. Multiple roots get a common central topic. The [outline limits](suite.md) apply. |
| `flow.save` | Write to `path` or the current file. Explicit `overwrite: true` permits replacing an existing or externally changed map. |
| `flow.node.add` | Insert `text` relative to `target`. The new stable ID is returned as `node_id`. |
| `flow.node.rename` | Replace the text of `id` with `text`. |
| `flow.node.move` | Move `id` and all descendants relative to `target`. |
| `flow.node.collapse` | Set a branch's `collapsed` boolean. Hidden descendants remain in the file. |
| `flow.node.delete` | Remove the entire branch at `id`. |
| `flow.undo`, `flow.redo` | Restore one verified map outcome. No file or plugin operation runs during restoration. |

For add and move, `placement` defaults to `child` (last child, expanding the
target). Use `before` or `after` for sibling order. The root has ID 1 and
cannot move, be deleted or have siblings. Moving into the source subtree
fails. All edits stage and validate the resulting tree before publication.

Each reply contains `flow_revision`, `generation`, `node_id`, `node_count`,
`dirty`, `path`, `can_undo` and `can_redo`. The node ID suggests where to focus
after a command. State also includes `nodes` in preorder. Pass the last
`flow_revision` as `expected_flow_revision` on any mutation to reject stale
requests. Revisions advance on content changes, history travel, saves and
document replacements. New, Open and Import increment the generation,
clear history on success and require `discard: true` if changes are pending.
Root and topic IDs are scoped to a generation. Undo followed by a new edit
drops the redo branch without recycling IDs.

The outer action revision and `expected_revision` continue to refer to Paint.
Flow writes cannot join an atomic Paint transaction. Direct Flow commands
leave Paint history, replay and revision alone. The undo and redo stacks
each retain at most 64 snapshots or 8 MiB of encoded outcomes, whichever
comes first. A SHA-256 check and tree validation precede each restoration.
Only current content travels in a file. Returning to saved content clears
the dirty marker even after Undo.

## File format

Version 1 uses a bounded UTF-8 JSON object. Each parent precedes its
children and each subtree is contiguous. IDs are positive integers below
`next_id`, a 32-bit unsigned counter. Font, selection, zoom, positions,
drafts, undo stacks and source paths stay outside the file.

```json
{
  "format": "MiCoPi Flow",
  "version": 1,
  "next_id": 3,
  "nodes": [
    {"id": 1, "parent": null, "text": "Story", "collapsed": false},
    {"id": 2, "parent": 1, "text": "Scene 1", "collapsed": false}
  ]
}
```

A file can contain up to 1,024 topics, 32 levels below the root and 256 KiB
of topic text. Each label needs 1–512 Unicode characters on a single line
with some non-whitespace content. Files larger than 1 MiB, unknown versions
or fields, duplicate IDs, missing parents, cycles and invalid order fail
before the current map is replaced.

Save checks the tracked file's last known bytes, writes and syncs a unique
sibling, then rechecks the destination before atomic replacement. A changed
or missing tracked file requires explicit overwrite or Save As. This check
cannot lock out a concurrent writer between validation and replacement.
Paths must name regular `.micoflow` files. Symbolic links and renamed Paint
projects cannot be overwritten.

## Checks

Run `cargo test --locked --lib application::flow::` and
`python scripts/smoke-flow.py --cli target/release/micopi-cli.exe` with a
matching build. These check tree edits, history, file failures and equivalent
JSONL/MCP results. Interactive Windows acceptance is separate.
