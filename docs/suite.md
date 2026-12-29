# MiCoPi Home, Paint, Flow and Note

Start `MiCoPi.exe` to choose a workspace. Select a card with the pointer or use
Tab and Enter. From Paint, click the **M** mark or choose **File > MiCoPi Home**.
From Home, Flow and Note, choose a product in the title bar.

## Paint

**Paint** returns to the current artwork. **New Canvas** and **Open Artwork**
request the existing Paint commands, including the unsaved-artwork confirmation.
If a Paint dialog is still open, return to Paint to finish it first. An asterisk
marks unsaved work. The title also names changes in another product, for
example `Paint *` or `Flow *`. Exit checks each unsaved document separately.

Navigation retains Paint's history, view, drafts and dock tree. Floating panels
leave the screen outside Paint and are rebuilt from that tree on return.
A named layout is still a Paint panel arrangement. Product switching does
not save a named layout, create a replacement canvas, commit a Paint draft
or add a Paint Undo step. Finish an active contact before switching.

## Flow

[Edit a mind map](flow.md) starting from one central topic, or choose **Open…**
to resume a `.micoflow` file. Double-click to edit, use Tab to add a child
and drag a branch to another topic in either automatic layout. Ctrl+click
topics or drag a box to [select several topics](flow.md#selection-and-arrangement).
Use **Style** to change their appearance together. In **Free**, open
**Arrange** to tidy a row, align edges or distribute topics. Hold Alt
while dragging to bypass snapping, or Space to pan. Choose a single topic
and **Connect** to draw a labeled cross-link. **Export…** publishes a PNG or
SVG. Choose **Save** to keep an editable file. Switching products retains
the map, zoom, layout and history. Leaving the editor commits valid text.
Resolve an invalid or conflicting draft before switching.

## Note and the Markdown outline

**Note** displays selectable Markdown source with line numbers. Select a heading
in the outline to scroll to its line. In Flow, choose **Note outline** to
browse the same headings as a read-only forest. Drag to pan, scroll to zoom
and choose **Fit to Window** to recenter. The first visit shows an example
story. Choose **Open Markdown…** in either reader to open a local UTF-8 file.

Both readers use that snapshot until another file opens successfully. A failed
read keeps the last snapshot visible. Open it again to see external changes.
Closing the application drops the preview. Neither reader writes Markdown or
interprets links, HTML, images, scripts or plugin workflows.

Choose **Back to map** to resume the current mind map. **Use as map** copies
the headings into a separate unsaved Flow document after a discard check.
Edits to the map leave the Note snapshot and the original file alone.

The outline recognizes one to six leading hash marks followed by a space or tab,
up to three spaces of indentation, and skips backtick and tilde fenced blocks.
Setext headings and inline Markdown formatting are outside this preview.
Limits are 1 MiB, 32,768 lines, 16,384 UTF-8 bytes per line and 512 headings.

## Startup and automation

Use one of these startup options for a direct destination.

```powershell
.\MiCoPi.exe --product home
.\MiCoPi.exe --product paint
.\MiCoPi.exe --product flow
.\MiCoPi.exe --product note
```

A plain `--preview <path>` or combined `--config-dir` and `--plugins` launch
retains Paint startup unless a product is given. Settings and binding previews
always enter Paint. Older customized workbench manifests missing the switch
operation fall back to Paint. The standard desktop still initializes the Paint
runtime and attachment endpoint at startup. Existing canvas commands target
Paint even while another product is visible.

The workbench exposes these actions through the shared registry. For an
attached Windows desktop use `call` with that profile's session endpoint.
The example uses a relative profile directory. In PowerShell 7.3 or later
with standard native argument passing, run the following commands.

```powershell
.\micopi-cli.exe call suite.switch '{"destination":"note"}' --attach .\profile\session.json
.\micopi-cli.exe call suite.state '{}' --attach .\profile\session.json
```

The `run` command processes JSONL in its own headless session. GUI attachment
supports `call`, `actions` and `mcp`.

`suite.switch` accepts exactly one destination from the four lowercase IDs above.
A desktop reply with `queued: true` acknowledges admission only. Poll
`suite.state` for `active` and `last_result.status` (queued, applied or failed).
The result describes the latest request. Wait for one switch before sending
another. The host checks input again at presentation time. Navigation is
excluded from document transactions, revisions and direct action recording.
The state query is read-only. Headless switches report
`presentation_unavailable`, and the headless query returns `available: false`
with a null active destination. Preview content and paths are local to the
desktop and absent from these replies.

## Verification

Run the focused `suite_` tests with the matching native plugins and
`scripts/smoke-runtime.py` with both desktop and CLI executables. Check that the
same dirty painting, floating panels, draft and Undo survive a round trip through
all views. Test cancellation of close and file dialogs, narrow and wide layouts,
four languages and real Windows Ink separately. Offscreen tests cannot verify
OS focus, native window placement, hardware input or system glass.
