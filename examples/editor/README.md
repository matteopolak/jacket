# Jacket editor

A small native editor with tabs, a watched file tree with file icons, plain/regex search, a command
palette, context menus, a problems list, native file dialogs, IME composition, proportional UI text,
language features from this repository's `jailsp`, and a debugger that runs `jacket debug`. Its windows are built from `Extensions/UI`
the way the game engine's editor is: the same theme, an integrated title bar that holds the menus,
and a dock of panes you can drag, split and tab. Editing, saving, search and formatting remain
available if the server cannot start.

## Run and configuration

```sh
cargo build -j 3 -p jaic-cli -p jai-language-server
jaic examples/editor/main.jai -exe "$T/editor"
"$T/editor" examples/editor
"$T/editor" path/to/file.jai
"$T/editor" --smoke
```

`Extensions/Args` handles the optional path, `--smoke`, and `--help`. Put `jailsp` on `PATH` or set
`JAI_EDITOR_SERVER` to its absolute path (`off` disables it). `JAIC_STDLIB` is inherited by the
server. `JAI_EDITOR_CONFIG` overrides `~/.jai-editor.json`; settings include font size, tab width,
theme (see [Color themes](#color-themes)), line numbers and the dock layout. A font size of 0 (the default) uses the theme's code size.
The config path is copied into owned storage across frames.
`JAI_UI_FONT` selects the proportional face; code uses the MONO slot.

## Debugging

The editor debugs on Linux and macOS. It runs `jacket debug`, which builds the program and drives an
installed `lldb-dap`; when `lldb-dap` is missing, `jacket` says how to install it. Put `jacket` on
`PATH` or set `JAI_EDITOR_DEBUGGER` to its absolute path.

1. Open a folder. F5 debugs the project of its `jacket.toml`, else its `main.jai`, else the `.jai`
   file in use.
2. Click left of a line number, or press F9, to set or remove a breakpoint. A breakpoint is grey
   until the debugger has placed it.
3. Press F5. The editor saves changed files, because the build reads the disk, and opens the Debug
   pane beside the files and the Debug Console below.

| Key | Action while debugging |
| --- | --- |
| F5 | Start, or continue a paused program |
| Shift+F5 | Stop |
| F6 | Pause |
| F9 | Set or remove a breakpoint on the caret's line |
| Shift+F9 | Give that breakpoint a condition |
| F10 / F11 / Shift+F11 | Step over / into / out |

The same actions are buttons in the Debug pane, entries of the Debug menu and commands in the
palette, which also has Restart Debugging. At a pause, the program's line is highlighted, the Debug
pane lists the call stack and the variables, and a variable with members loads them when you open it.
Click a frame to see its line and variables. Right-click a variable and choose "Set Value…" to type a new one, an expression of the selected frame; Enter writes it and Escape leaves it. The Debug Console shows the program's output and the
debugger's messages; type an expression in its input line to evaluate it in the selected frame.

A breakpoint with a condition stops only when the expression is true, and has its own colour. The
expression is Jai, read in the frame that reaches the line. An empty condition stops every time.

To watch an expression, press the + beside WATCH or run "Add Watch…". It is evaluated in the selected
frame at every stop, and saved in the configuration with the breakpoints. The chevron beside a struct,
array or table opens it into its members.

While paused, rest the pointer on a name to see its value, or put the caret on it and run "Evaluate at
Caret".

You can edit while the program is paused. Breakpoints and the highlighted line move with the text,
and the program keeps running the code it was built from until you restart it. Breakpoints are saved
in the configuration with the open files and come back on the next start of the same folder.

## Semantic colours

With `jailsp` running, the editor asks it for each `.jai` document's semantic tokens after every change and paints
them over the lexical colours, through the theme's code roles (`syntax_function`, `syntax_namespace`,
`syntax_enum_member` and the rest). The last answer stays on screen when the next one is computed, and moves with
the text typed since, so colours do not flash off; a token that was typed into goes back to its lexical colour
when the answer arrives. After the first answer the editor asks only for what changed (`full/delta`, with the server's result id), and a document with no colours yet also asks for the lines in view (`range`), so a big file is coloured at once. It answers the server's `workspace/semanticTokens/refresh`, which the server sends when a change elsewhere recolours open files, by asking again. `EDITOR_SMOKE_LANGUAGE=1` starts the server for a smoke picture.

## Color themes

Run "Preferences: Color Theme" from the command palette to choose a theme. The list shows each theme as the highlight
moves through it; Enter keeps one and writes its id to `theme` in the configuration file, and Escape puts back the
saved theme. Nothing restarts. A configuration file that cannot be read or parsed is never written over: the status bar says so, a click on it opens the file, and nothing is saved until the editor has loaded it. The themes are the ones `Extensions/UI` bundles: `jacket-dark` (the default),
`jacket-light`, `catppuccin-mocha`, `catppuccin-latte`, `dracula`, `nord`, `gruvbox-dark`, `tokyo-night`, `one-dark`,
`solarized-dark` and `solarized-light`; an unknown `theme` value gives the default, and `dark` and `light` from earlier
versions still mean the two Jacket themes. Source colours come from the theme's code roles (`syntax_keyword`,
`syntax_string` and the rest), so every theme colours the same tokens.

For a picture in a given theme, set `EDITOR_SMOKE_THEME` to its id beside the usual smoke variables:

```sh
EDITOR_SMOKE_GPU=1 EDITOR_SMOKE_THEME=nord EDITOR_SMOKE_OPEN=examples/editor/theme.jai \
  EDITOR_SMOKE_SHOT=nord.png "$T/editor" --smoke
```

## Keys and menus

Use Cmd on macOS and Ctrl on Windows/Linux unless stated otherwise.

| Key | Action |
| --- | --- |
| O / Shift+O | Open file / open folder |
| S / Shift+S | Save / Save As |
| W | Close tab; request twice to discard modified text |
| Z / Shift+Z | Undo / redo |
| X / C / V / A | Cut / copy / paste / select all in the focused field |
| F / L | Toggle find / line numbers |
| Shift+F | Format document as one undoable edit |
| F1 / F12 | Hover at caret / go to definition |
| Alt+Left | Return from definition (one saved location) |
| Ctrl+Space | Open completion choices |
| Shift+P | Command palette |
| B / Shift+M | Show or hide the file tree / problems |
| = / - / 0 | Zoom in / zoom out / actual size; the zoom is saved in the configuration |
| Ctrl+` | Show or hide the terminal |
| F2 | Rename the symbol at the caret (jailsp), in every file that uses it |
| Escape | Dismiss popup, palette or path prompt |

Diagnostics have squiggles and a clickable list. Completion opens when you type a character the server names (such as `.`) or press Ctrl+Space,
and narrows as you keep typing the word; Up, Down, Enter, Tab and Escape drive the list, Ctrl or Cmd
with Space shows or hides the documentation beside it, and the server's `textEdit` and
`additionalTextEdits` are applied as one undo step. Snippets report a status message. Formatting uses
`Extensions/Jai_Format` and the nearest `jacket.toml`, including its ignore list.

The sidebar header shows the folder's name with its full path as a tooltip. The File, Edit, View and Go menus are in the title bar and route through the same key path as
physical shortcuts. macOS uses NSOpenPanel/NSSavePanel; Windows uses Unicode common file dialogs and
the shell folder browser. Linux has no native dialogs; shortcuts and the in-app path prompt work
there. Unsupported/failed dialogs open the prompt; cancellation leaves it closed. The fallback Save As
prompt writes directly without overwrite confirmation.

The same prompt (under the title bar) asks for the name of a new file or folder and for a new name
when you rename.

### Panes and menus

- Every pane is a rounded panel on the window background with a gap between panels: the sidebar a touch lighter, the editor and problems on one surface and the terminal on its own (theme roles `sidebar`, `editor` and `terminal`). Files, the editor, problems and the terminal are panes of a dock. View > Explorer, Problems and
  Terminal, the palette, their shortcuts (Cmd or Ctrl with B, and Shift+M; Ctrl+` for the terminal) and
  the status bar show and hide them. Problems opens only when you ask for it; the
  status bar counts errors and warnings and has the terminal button. Drag a pane's tab to move it,
  split a group by dropping on an edge, or pop it out into its own window. The layout is saved in
  the configuration; View > Reset Layout restores it.
- Right-click a file or folder in the tree for Open, New File, New Folder, Rename, Delete (moves to the
  trash on macOS and Linux), Copy Path, Copy Relative Path, Reveal in Finder / File Explorer and Open in
  Terminal, which opens the integrated terminal there.
- Right-click a tab for Close, Close Others, Close All (tabs with unsaved changes stay open), Copy Path,
  Copy Relative Path and Reveal.
- Cmd or Ctrl with `\` splits the group that has the keyboard: a new group opens on its right, with its own tab strip, and shows the tab in use again. Both groups edit the same text, undo history and unsaved state, and each keeps its own caret, selection and scroll position; closing the tab in one group leaves the other. Split Editor Down in the View menu and the palette opens the group below. Groups split as often as you like, in rows and columns inside each other, and a group with no tab left closes and gives its room to the group beside it. Cmd or Ctrl with Alt and `\`, the tab menu's Move to Next Group and the palette send a tab to the next group, and Close Editor Group moves the tabs of the group that has the keyboard into the group beside it. Drag a tab along its strip to reorder it, onto another group's strip to move it, onto the middle of a group's text to move it there, or onto an edge of the text to split that group on that side with the tab in the new group. Every split keeps its share of the room when the window resizes, and dragging a divider changes it. A click gives a group the keyboard, and files opened from the tree go to the group that has it. The groups and the files open in each one, with the tab each shows, are saved in the configuration beside the dock's layout and come back on the next start of the same folder. A file that no longer exists is skipped, and a group with no file left closes.
- Resting the mouse on a word for 0.4 s shows a popup under it with the diagnostics on that range, coloured by severity, and the language server's hover text, drawn from its Markdown (code in the editor's colours, lists, rules, wrapped paragraphs); moving off the word and the popup hides it. F1 shows the same at the caret.
- F2 on a name asks `jailsp` whether it can be renamed and shows a prompt at the caret; Enter makes the edits in every file that uses the name. Each file opens in a tab with its edits as one undo step and is not saved. Renaming a file is in the tree's menu.
- Right-click the text for Cut, Copy, Paste, Select All, Go to Definition, Show Hover, Rename Symbol, Trigger
  Completion, Format Document, Find and the palette.
- The command palette (Shift+P with Cmd or Ctrl) lists every command with its shortcut; typing keeps the
  commands whose letters appear in order.
- Problems lists the diagnostics of every open file; a click moves the caret there.
- The terminal is a bottom pane with a shell in the project folder (`$SHELL`, `%COMSPEC%` on Windows), on a real
  pseudoterminal through `Extensions/Terminal`. The status bar button, Ctrl+` and the palette toggle it; its
  shell is started on first use and a second "Open in Terminal" changes the running shell to that folder. Showing
  the pane again types nothing into the shell. On Linux and Windows, Ctrl with a key goes to the terminal while it has the
  keyboard (Ctrl+` and Ctrl+Shift shortcuts stay the editor's).

Closing the window with unsaved changes asks whether to save them all, discard them or stay. Saving a file that changed on disk since it was read asks whether to overwrite it or reload it, so the text from outside is not lost without a word.

Opening a folder replaces the file tree and watcher, retaining tabs. Save As writes successfully
before changing identity, rejects another tab's canonical path, and closes/reopens its LSP URI.

## How it works

`editor.jai` owns documents, tree, search and settings. `ui.jai` declares the widgets: the title bar,
the dock's panes, the palette's commands, the context menus and the status bar. `files.jai` creates,
renames, trashes and reveals files. `native.jai` owns the menu model, dialog outcomes and Save As. `main.jai` starts the native loop or the shared headless
session in `smoke-session.jai`; `smoke.jai` retains the standalone interpreted entry point.

The widgets are declared once. `build` runs a single time, inside `mount` (or `run_app`), and
what changes afterwards is a signal that a widget reads. `open_editor(ed, ui, ...)` creates the
signals (active tab, status text, search and prompt state, line numbers) and
`Document` carries three of its own (version, dirty flag, caret) that `sync_doc` keeps current. The
status bar, the tab marks, the match count and the prompt text are `label`/`bind` bindings
and the signal or memo flags of `tab` and `list_item`, so a keystroke repaints a label or two and
builds nothing. The file tree and the tabs are `each` lists keyed by path and by document; the
search bar, the prompt and the language popups are `show` branches; problems is an `each` list of
every open document's diagnostics. The one part that is built again is the pane under the tabs, when the active document or the line-number setting changes (a
`Text_Edit` can be shown by one editor at a time, so its widget is taken down before the next is
made). Shortcuts, Escape and the language keys are one `ui.on_key` handler (`global_keys`); the
file watcher and the language server are read by a timer that arms itself with an effect and runs
only while one of them exists. Documents closed in a handler are freed by `reap_documents` once a
frame has taken down the widgets that showed them. The editor widget reports edits and caret moves
only through its input handler, which `build_pane` wraps to call `sync_doc`.

`rpc/module.jai` owns a stdio child and its byte-counted frames, which the language server and the
debug adapter both use. A bounded writer queue/thread keeps writes outside UI frames. Each poll reads
both output pipes with timeout zero. Limits: 8 MiB/frame and 16 MiB queued output.

`lsp/module.jai` owns JSON-RPC request IDs, cancellation,
URI escaping and UTF-8/UTF-16 conversion. Each poll parses at most 32 messages, and the server has 15 seconds to
initialize. Shutdown kills/reaps the child and
joins the writer. `language.jai` synchronizes document lifecycle and incremental changes; replies
must match document, version and caret. The server starts with `trusted=false`.

`dap/module.jai` is the Debug Adapter Protocol client. It has no UI: `start` begins a session, `poll`
reads what has arrived, and the panes read its frames, variables and output. `debug.jai` holds the
breakpoints and draws the two panes. An open document keeps its breakpoints as line marks, which move
with its text. The program's line numbers are those of the files as built, so `lines.jai` maps a line
between that text and the edited one.

`Extensions/Desktop` owns native dialogs and opt-in text services (the editor draws its own menu bar). It temporarily filters
AppKit event retrieval during its pump and subclasses the existing content view for
NSTextInputClient. Windows subclasses the window procedure and reads IMM32. Other programs keep
the existing Input/Window_Creation API and behavior. Composition messages carry positions among
ordinary Input events; UI merges both streams in order. Callbacks between pumps are retained in
a pending queue for the next frame. Detach restores the original native hook.

UI keeps preedit outside Text_Buffer, leaving dirty flags and undo unchanged until commit.
Commit replaces the selection as one undo group; cancellation/focus loss clears preedit. The
focused widget supplies candidate-window geometry. FreeType pair adjustments are cached by size
and Unicode pair; measuring, drawing, selection and hit-testing share them. MONO remains unkerned.
This does not provide full script shaping or bidirectional layout.

## How to change it

Add language operations in `language.jai`, checking versions before applying replies and freeing
owned JSON. Keep the Client/Process addresses stable until shutdown. Add framing/coordinate cases
in `tests/protocol.jai` and live-server cases in `smoke-session.jai`. Debug protocol cases go in
`tests/dap.jai`, with the scripted adapter `tests/fake-adapter.sh`, and pane cases in
`tests/debug-panes.jai`; never block on pipes in a handler
or timer.

Add unique IDs and ASCII-letter/Shift shortcuts to `editor_menus`; its entries fill the menu bar.
Other commands go in `EDITOR_COMMANDS` (the palette) and, if they need a menu item, in a `fill_*_menu`
procedure. Application shortcuts belong in `global_keys`; focused text actions already go through UI.
Extend platform integration in `stdlib/Extensions/Desktop/`, with its tests and
`UI/tests/native-menus.jai`. Native resources belong to the window thread; detach text services
before destroying the window. Dialog paths are owned.

Keep preedit outside the document buffer. Text layout changes must update width, offsets,
hit-testing and drawing together, using real fonts in tests. On macOS, Arial exposes a legacy
AV kerning pair; the default Helvetica may return zero. For visual checks:

```sh
JAI_UI_FONT='/System/Library/Fonts/Supplemental/Arial.ttf' "$T/editor" .
```

## Checks and dependencies

```sh
(cd examples/editor && jacket test -j 3)
jaic examples/editor/main.jai -interp -- --smoke   # no GPU or linker needed
sh examples/editor/tools/smoke.sh
(cd stdlib/Extensions/Desktop && jacket test -j 3)
(cd stdlib/Extensions/UI && jacket test -j 3)
```

The smoke script builds into `T` (a removed temporary directory when unset) and runs the real binary's `--smoke`:
editing, search, clipboard, config, menu routing/dialog fallback, Save As, composition/undo,
real-font kerning, and live diagnostics/hover/definition/completion/synchronization/formatting.
Absent jailsp skips live checks; `EDITOR_REQUIRE_LSP=1` makes it required for a direct run.
`EDITOR_REQUIRE_DEBUGGER=1` adds a real debugger run, which needs `lldb-dap`; the script sets it when
it finds `jacket` beside the compiler or in `JACKET`, and fails in CI when it finds neither. The
session advances the UI's clock by a tenth of a second per frame instead of waiting, so the poll
timers and the caret blink come due on their own.
`EDITOR_SMOKE_GPU=1` enables optional screenshot coverage; `EDITOR_SMOKE_OPEN` names the file to show
`EDITOR_SMOKE_SHOT` where to keep the PNG, and `EDITOR_SMOKE_SCALE` the device pixels per point (2 for a Retina picture). Native UI appearance and interactive
input methods require a desktop session; headless tests cannot verify them.

Dependencies include Process, Thread, Unicode, file/watcher/clipboard modules,
Extensions/{Args,Json,Jai_Format,Text_Buffer,UI,Desktop}, FreeType, native window libraries and
WebGPU. Tests for protocol, layout, menu models and synthetic composition need no GPU or window.
