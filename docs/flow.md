# MiCoPi Flow

A Session owns one mind map alongside its Paint document. A topic is inert
Unicode text. Editing a map does not draw pixels, run a workflow, interpret
links or write the Markdown source.

## Editing on the desktop

Choose **Flow** in [MiCoPi Home](suite.md), or run `MiCoPi.exe --product flow`.
A new document starts with a central topic. Double-click its label, type a
title and press Enter. Press Tab, type a child topic, then Enter to confirm.
Press Enter again to start its next sibling.

| Gesture | Result |
| --- | --- |
| Click a topic, then F2, or double-click it | Select the entire label for inline editing. Enter or clicking away commits valid text. Esc cancels the draft. |
| Tab or **+ Child** | Append a child, expanding the parent. Creating and naming a topic is one Undo step. |
| Enter or **+ Sibling** | Insert after the selected branch. At the root, Enter starts a child. |
| Arrow keys | Move between visible topics. Follow a branch outward or return toward its parent. |
| Drop in the middle of a topic | Move the complete branch under it. A highlighted outline shows the target. |
| Drop at its top or bottom edge | A line marks insertion before or after a sibling. The root accepts only children. Empty or cyclic drops leave the map unchanged. |
| **Collapse**, **Expand** or a branch's minus/plus button | Hide or reveal all descendants. |
| Delete or Backspace | Remove the selected branch. Undo restores its full subtree. |
| Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z | Undo or redo a map change. The text field handles its own typing history while focused. |
| Drag the background, scroll, or choose **Fit to Window** | Pan, zoom around the pointer or recenter the full map. |
| Ctrl+N, Ctrl+O, Ctrl+S or Ctrl+Shift+S | New, Open, Save or Save As. The first save opens a file chooser. |

**Balanced** distributes branches around the root by visible leaf count.
**Right tree** arranges all branches to the right in file order. Both layouts
recompute automatically when the tree changes. Branch colors follow the
top-level topic ID when siblings change order. A nested branch inherits its
new parent’s color. Drag labels stay clear of the active drop target and
insertion line. Layout, zoom and panning stay in the current view and never
mark the document dirty.

Use **Note outline** to preview a Markdown file, then **Use as map** to copy
its headings. **Back to map** leaves the preview without importing. New, Open,
Import and Exit protect unsaved changes. Cancel a discard prompt to return
and save. When a file changes outside Flow, use Save As with another name.
If an attached client changes the map during typing, copy the retained draft
before discarding it and reopening the topic.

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
For a direct `flow.import`, the `events.list` entry records the byte count
and discard flag on success or failure. It omits the Markdown source.
A workflow or pipeline can still retain its own supplied parameters.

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
JSONL/MCP results. Run `cargo test --locked --lib desktop::suite::` with
matching Windows plugins to cover keyboard, drag, layout, navigation and
unsaved state. Interactive Windows acceptance is separate.
