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
| Click, Ctrl+click or Shift+click | Select one topic, toggle membership or add a topic. |
| Drag from empty space | **Box select** starts on. Drag in either direction to select every visible topic the box touches. Shift adds, Ctrl toggles. |
| Ctrl+A | Select all unfolded topics, including those outside the viewport. In a text field, select its text. |
| Esc or click empty space | Clear the selection. Esc cancels an active gesture or draft first. |
| Click a topic, then F2, or double-click it | Select the entire label for inline editing. Enter or clicking away commits valid text. Esc cancels the draft. |
| Tab or **+ Child** | Append a child, expanding the parent. Creating and naming a topic is one Undo step. |
| Enter or **+ Sibling** | Insert after the selected branch. At the root, Enter starts a child. |
| Arrow keys | Move between visible topics. Follow a branch outward or return toward its parent. |
| Drop in the middle of a topic in an automatic layout | Move the complete branch under it. A highlighted outline shows the target. |
| Drop at its top or bottom edge in an automatic layout | A line marks insertion before or after a sibling. The root accepts only children. Empty or cyclic drops leave the map unchanged. |
| **Collapse**, **Expand** or a branch's minus/plus button | Hide or reveal all descendants. |
| Delete or Backspace | Remove a single selected branch. Undo restores its full subtree. |
| Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z | Undo or redo a map change. The text field handles its own typing history while focused. |
| Space+drag or middle-drag | Pan over topics or the background. Turn off **Box select** to pan with a plain background drag. |
| Scroll or choose **Fit to Window** | Zoom around the pointer or recenter the full map. |
| Ctrl+N, Ctrl+O, Ctrl+S or Ctrl+Shift+S | New, Open, Save or Save As. The first save opens a file chooser. |
| Drag a selected topic in **Free** | Move all selected topics by the same amount, keeping their branches connected. Hold Alt to bypass **Snap**. |
| Ctrl+drag a single topic in **Free** | Move a whole branch, including any folded children. |
| Shift+drag a single topic in **Free** | Reorder or reparent the branch as in an automatic layout. Free positions are preserved. |
| **Style** | Change colors, shape and type for the selection in any layout. |
| **Arrange** | Switch to Free, then tidy, align or distribute selected topics. |
| **Connect** and click another topic | Add a directed link. Esc cancels the pending connection. |
| **Links** or click a dashed arrow or its label | Inspect incoming and outgoing links. Edit a label or color, or remove one connection. |
| Ctrl+E or **Export…** | Choose PNG or SVG, scale, theme and background. Review the size before opening the native file chooser. |

**Balanced** distributes branches around the root by visible leaf count.
**Right tree** arranges all branches to the right in file order. Both layouts
recompute automatically when the tree changes. Branch colors follow the
top-level topic ID when siblings change order. A nested branch inherits its
new parent’s color. Drag labels stay clear of the active drop target and
insertion line. The selected layout travels with the document. Pan, zoom
and panel visibility stay in the view.

In **Free**, arrows navigate by screen direction. With one topic selected,
**Style → Reset free positions** starts the entire map again from the balanced
arrangement. Undo recovers the previous positions.
In narrow views the style and link panels bring the selected topic into
focus. **Fit to Window** restores the whole diagram.

## Selection and arrangement

Try box-selecting three siblings, opening **Arrange** and choosing **Switch
to Free** if needed. **Tidy row** lines up their centers and spaces the
cards in one edit. **Tidy column** stacks them vertically. Drag the selection
to place it. Hold the pointer just inside a canvas edge to pan during a drag.
Esc or a release outside the canvas cancels a box or move. One Undo reverses
a completed edit. Changes to the selection alone leave Undo history intact.

- **Align to selection** lines up two or more topics against the outer
  edges or center of the selection. This changes only the chosen axis.
- **Equal gaps** keeps the two end topics in place and equalizes the space
  between card edges. **Equal centers** spaces the centers instead. Both
  require at least three topics. For overlapping topics or a short span,
  use a tidy command to make room. See [Batch edits](#batch-edits) for
  ordering and rounding.
- **Snap** shows alignment guides near the centers and edges of other
  on-screen topics. Two capped lines indicate equal gaps between neighbors.
  The snap range is six screen points, capped at 24 map units. Disable
  **Snap** in the toolbar or hold Alt while dragging for precise placement.

The selection includes only visible topics. Folding a branch drops its
hidden children from the set. A group move leaves unselected descendants
and linked neighbors in place. Select one topic to rename, add, delete,
reparent or connect. Selection outlines, guides and tool toggles stay out
of saved maps and exports.

**Style** marks differing values as **Mixed**. Changing one field preserves
other properties on each selected topic. For example, choose **Pill** to
unify shapes while keeping each branch's own colors.
Choose a color preset under **Style**, or enter a six-digit RGB value in
**Fill**, **Border** or **Text**. A preset supplies fill and border colors
and lets Flow choose contrasting text. The circular arrow clears one custom
color. **Reset style** restores all selected topics' defaults. A custom
border also colors the line from its parent. Enter or leaving an input field
commits the edit. Ctrl+S includes a pending valid field.

## Links and files

To connect two topics in different branches, select the source, click
**Connect**, then click the destination. Use **Links** to choose an incoming
or outgoing arrow, including a link to a currently hidden topic. Give the
arrow an optional label and color. The route tries to avoid topics and
other labels. Very dense maps can still have crossings. Move topics in
**Free** to open up space. A link neither changes parentage nor opens a URL.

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
| `flow.export` | Write all visible topics and connections to a PNG or SVG at `path`. See [Publishing](#publishing). |
| `flow.save` | Write to `path` or the current file. Explicit `overwrite: true` permits replacing an existing or externally changed map. |
| `flow.node.add` | Insert `text` relative to `target`. The new stable ID is returned as `node_id`. |
| `flow.node.rename` | Replace the text of `id` with `text`. |
| `flow.node.move` | Move `id` and all descendants relative to `target`. |
| `flow.node.collapse` | Set a branch's `collapsed` boolean. Hidden descendants remain in the file. |
| `flow.node.delete` | Remove the entire branch at `id`. |
| `flow.layout` | Choose `layout` from `balanced`, `right` or `free`. Pass `reset: true` to forget stored positions first. |
| `flow.node.position` | In free mode, set the center of `id` to integer map coordinates `x` and `y` (−131072 to 131072). Add `branch: true` to translate the entire subtree by the same offset. |
| `flow.node.style` | Replace the `style` of `id`. An empty object restores the default appearance. |
| `flow.nodes.style` | Patch only named fields on visible `ids`, clear automatic overrides or reset all selected styles. |
| `flow.nodes.translate` | Move exactly the named `ids` by integer `dx` and `dy` in Free layout. |
| `flow.nodes.arrange` | Apply an alignment, distribution or tidy `mode` to visible `ids` in Free layout. |
| `flow.link.add`, `flow.link.edit` | Create or replace the properties of the directed edge from `id` to `target`. Optional `label` (up to 80 characters on one line) and `color` (`#RRGGBB`). |
| `flow.link.remove` | Remove the directed edge from `id` to `target`. The branch order stays intact. |
| `flow.undo`, `flow.redo` | Restore one verified map outcome. No file or plugin operation runs during restoration. |

For add and move, `placement` defaults to `child` (last child, expanding the
target). Use `before` or `after` for sibling order. The root has ID 1 and
cannot be reparented, deleted or have siblings. Moving into the source subtree
fails. All edits stage and validate the resulting tree before publication.

Each edit returns `flow_revision`, `generation`, `node_id`, `node_count`, `layout`, `link_count`,
`dirty`, `path`, `can_undo` and `can_redo`. The node ID suggests where to focus
after a command. State also includes `nodes` in preorder and `links` in creation order. Pass the last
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

## Batch edits

Pass an array of distinct, visible topic IDs in `ids`. The first ID suggests
focus after the edit. A rejected request leaves the entire map and both
history stacks intact. Each content change advances `flow_revision` once and
has one Undo step. A no-op keeps the revision and redo history. The caller
chooses the exact topics to edit. Neither children nor linked neighbors join
the set automatically.

With `flow.nodes.style`, supply a partial `style` object, a `clear` array
or both. List any of `fill`, `stroke`, `text` and `bold` in `clear` to
restore automatic values. Each property can appear only once. To restore
every default use `reset: true` alone with `ids`. The singular
`flow.node.style` still replaces a complete style.

```json
{"action":"flow.nodes.style","args":{"ids":[2,5],"style":{"fill":"#DBF4EA"},"clear":["text"]}}
{"action":"flow.nodes.translate","args":{"ids":[2,5],"dx":-24,"dy":15}}
{"action":"flow.nodes.arrange","args":{"ids":[2,5,6],"mode":"distribute_horizontal_gaps"}}
```

Translate and arrange require `free` layout. Coordinates are integral map
units. Arrangement uses the same topic rectangles as the canvas, including
the larger central topic. It rounds final centers to the nearest unit.

| Mode | Minimum | Behavior |
| --- | --- | --- |
| `left`, `horizontal_center`, `right` | 2 | Align horizontal positions to the selection bounds. |
| `top`, `vertical_center`, `bottom` | 2 | Align vertical positions to the selection bounds. |
| `distribute_horizontal_gaps`, `distribute_vertical_gaps` | 3 | Equalize edge gaps between fixed endpoints. If the span is too short, use a tidy mode. |
| `distribute_horizontal_centers`, `distribute_vertical_centers` | 3 | Space centers evenly between fixed endpoints. Close centers may overlap. |
| `tidy_row`, `tidy_column` | 2 | Align and space topics with the normal layout gutters in a single edit. Keep the selection centered where the canvas permits. |

Distribution and tidy sort along the chosen axis, then the other axis, then
by ID. Reversing the input order leaves the resulting positions unchanged.
Files retain the existing v1 and v2 formats.

## Publishing

Call `flow.export` with a `.png` or `.svg` path. Optional `format` must match
the extension. Use `scale` from 1 through 4 for larger pixel dimensions,
`theme` of `paper` (default) or `graphite`, and `transparent: true` to
remove the background. The default scale is 1. Custom topic colors override
the palette. The output shows the whole visible diagram with a margin.
Folding hides descendants and their links. Pan, zoom, selection, editing
controls and the dot grid stay out of both formats.

```json
{"action":"flow.export","args":{"path":"outline.png","scale":2,"transparent":true}}
{"action":"flow.export","args":{"path":"outline.svg","expected_flow_revision":12}}
```

The receipt includes `path`, `format`, `width`, `height`, `bytes`, `sha256`,
`flow_revision` and visible `node_count` and `link_count`. No save marker,
history, revision or source path changes. Replacing an existing regular
output requires `overwrite: true`. Renamed Paint projects and symbolic links
are protected. PNG is bounded to 16,384 pixels per side and 16,777,216
total pixels before allocation. Use SVG for larger maps. SVG contains
vector geometry and escaped text. Each card retains its full label as a
title when the displayed text is shortened to fit.

The window-free renderer uses the same map units as the desktop and the
existing locked math, color, font and glyph packages. It uses installed
system fonts for Latin and CJK text with bundled Latin and emoji fallback.
Glyph availability and metrics can differ between machines. SVG viewers
use their local fonts. No fonts or executable content are added to SVG.

## File format

Version 1 uses a bounded UTF-8 JSON object. Each parent precedes its
children and each subtree is contiguous. IDs are positive integers below
`next_id`, a 32-bit unsigned counter. Selection, zoom,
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

Maps that use the default balanced layout and no design data save as v1.
Version 2 adds required `layout` and `links` fields alongside `nodes`.
A node may carry an optional `style` and a center `position` such as
`{"x":264,"y":-80}`. Free layout requires positions for every node, including
folded descendants. Entering it first captures the visible arrangement.
New topics receive a nearby unoccupied slot. Automatic layouts retain the
last free positions until a layout reset.

A style accepts three optional `#RRGGBB` colors (`fill`, `stroke`, `text`),
a `bold` boolean, a `shape` (`rounded`, `rectangle`, `pill`) and a font
`size` (`small`, `normal`, `large`). Each link has `from` and `to` topic IDs
and optional `label` and `color`. The endpoints must exist and differ.
A pair can have one link in each direction. Up to 1,024 links and 64 KiB of
link labels are allowed. Removing a subtree removes all incident links
in the same Undo step.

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
matching build. These check tree edits, history, design data, file failures,
visible-only export, output size guards and equivalent JSONL/MCP results. Run `cargo test --locked --lib desktop::suite::` with
matching Windows plugins to cover keyboard, drag, layout, navigation and
unsaved state. Interactive Windows acceptance is separate.
