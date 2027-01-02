# UI widgets

The larger pieces of [`Extensions/UI`](ui.md): panes you can rearrange, menus and popups, trees and tabs, completion and command lists, drag and drop, and panes that draw on the GPU. [UI](ui.md) explains apps, signals and layout first.

## Docking

A dock holds panes in tabbed groups that the user can rearrange, as in an editor. `create_dock(ui)` makes one, `dock_pane(dock, id, title, app, build)` registers a pane under an id that stays the same between runs and `dock_view(dock)` shows the dock, once, in the main window.

The user drags a tab to reorder it, onto the middle of another group to join it, or to an edge to split the group. Dropping it outside every window, double-clicking it or pressing the pop-out button moves the pane to its own window, and closing that window brings it back.

`dock_save(dock)` returns the layout as JSON, and `dock_load(dock, text)` restores it; bad text changes nothing and returns an error message. A split keeps one side's size in points and gives the rest to the other. `dock_central(dock, id)` names the pane that should take the spare room, such as a scene view; otherwise the larger side does.

`dock_move`, `dock_detach`, `dock_redock`, `dock_select` and `dock_close_pane` do from code what the mouse does, and `dock_remove_pane` forgets a pane for good. Rearranging builds the affected panes again, so keep a pane's state in your app and not in its widgets. `dock_panels(dock)` draws groups as rounded panels, and `dock_hide_header(dock, id)` drops the tab of a pane that's alone in its group.

## Split trees

For panes that are peers, such as the editor groups of a code editor, use `Split_Tree`: leaves with ids you choose, and splits that give each side a share of the room.

```jai
#import "Basic";
#import "Extensions/UI";

main :: () {
    tree := split_tree(0);
    split_leaf(*tree, 0, .RIGHT, 1);  // 0 | 1
    split_leaf(*tree, 1, .BOTTOM, 2); // 0 | (1 over 2)
    print("%\n", split_tree_save(*tree));

    left := split_remove(*tree, 1);   // 0 | 2, and 2 has 1's room
    print("% %\n", left, split_tree_save(*tree));
}
```

```text
{"axis":"horizontal","ratio":0.5,"first":{"leaf":0},"second":{"axis":"vertical","ratio":0.5,"first":{"leaf":1},"second":{"leaf":2}}}
2 {"axis":"horizontal","ratio":0.5,"first":{"leaf":0},"second":{"leaf":2}}
```

`split_view(tree, app, build)` shows the tree with a draggable divider in each split. `split_leaf` and `split_remove` change its shape and build the leaves again, and `split_tree_save` and `split_tree_load` keep it as JSON.

## Menus and popups

`popup(ui, anchor, data, build, options)` opens a layer at a rectangle or point. `Popup_Options.placement` is `.BELOW`, `.AT_POINT`, `.RIGHT_OF` or `.FILL`, and the popup flips or moves to stay inside the window. A click outside or Escape closes it, as does `close_popup(handle)`, which is safe on a popup already closed.

- `open_menu(ui, items, anchor)` and `context_menu(ui, items)` show a list of `Menu_Entry`, each with a `label`, `shortcut`, `icon`, `enabled`, `checked`, `on_select` and `submenu`, with `menu_separator()` between groups. The arrow keys, Enter, Home and End work.
- `menu_bar(menus)` is a row of menu titles.
- `dropdown(choices, selected)` is a combo box over a `Signal(int)`.
- `tooltip(node, text)` appears after the pointer rests on a widget.
- `caret_popup(ui, edit, data, build)` opens at an editor's caret, for hover text or completions. It stays where it opened, so close it when the caret moves. `text_offset_at` and `text_range_rect` help you find the word under the pointer and place a popup by it.

## Trees, tabs and terminals

`tree_view(model)` shows a file tree or anything like it, with icons, chevrons and selection, building only the rows in view. You describe the tree with the procedures of a `Tree_Model`: `count`, `item`, `selected` and `expanded`, and optionally `activate`, `context` and `decorate`.

`tab_strip(model)` shows document tabs, with close buttons and an unsaved dot, from a `Tab_Strip_Model`. Give it a `drop` procedure and tabs can be dragged, between strips too; your program then moves the document.

`terminal_view(session, options)` shows a shell from [`Extensions/Terminal`](terminal.md) and sends it keys, pasted text and the wheel.

## Completion and command palette

`suggest_list(ui, anchor, items, options)` is the completion popup of a code editor. Typing carries on in the text underneath, and you narrow the list with `suggest_query(list, word)`. Each `Suggest_Item` has a `label`, a `detail`, a `kind` (the language server protocol's numbers) and an `id`, which `on_accept` receives. Arrows and Page keys move, Enter, Tab or a click accepts, Escape closes, and Ctrl or Cmd with Space toggles a documentation panel if you give a `docs` procedure.

`command_palette(ui, commands, options)` is a field over a list of `Palette_Command`, each with a `label`, `shortcut`, `icon` and `on_run`. Typing filters by letters in order. A command's `on_preview` runs while it is highlighted, which suits a theme picker, and the close handler in `Palette_Options`, which runs before the chosen command, can undo the preview.

## Empty panes

When a pane has nothing to show, say what can be done. `empty_state(title, actions, options)` draws a title, with an optional small icon, above rows of `Empty_Action` that run on a click or from the keyboard. Where there's nothing to do, `empty_note(text)` is one muted line.

```jai fragment
empty_state("No file open", .[.{ label = "Open File…", icon = .FILE, shortcut = "Ctrl+O", on_select = open_file }], .{ icon = .FILE });
empty_note("No messages");
```

The `shortcut` is only text, so write the platform's modifier yourself.

## Drag and drop

`drag_source(node, kind, label, id, data)` lets a widget be dragged once the pointer has moved a little, and a plain click still clicks. `drop_target(node, accepts, on_drop, on_hover, can_drop, mark)` takes drops of that `kind`, or any with `""`, and highlights as `mark` says: `WHOLE`, `INSERTION` (a line at the nearest edge), `HALF`, or `ZONES`, for splitting, with `drop_zone(info)` naming where the drop landed. A target that can't take the payload is outlined in the error colour. A ghost follows the pointer and Escape cancels. Dock tabs drag on their own, apart from this.

## Icons and drawing

`icon(kind)` shows one of the built-in vector icons, `file_icon(name, directory, open)` picks one by file extension, and buttons, tabs, list items and menu entries take an `icon` option. In a `paint` procedure, `draw_line`, `draw_polyline`, `draw_triangle`, `draw_polygon` (convex), `draw_circle`, `draw_ellipse`, `draw_arc`, `draw_rect_gradient` and `draw_shadow` draw anti-aliased shapes.

`draw_image(ui, rect, image)` stretches straight-alpha RGBA8 pixels into a rectangle. It borrows them, so keep them alive until the frame has been presented, and pass a new `version` if you change them in place.

`Node_Style` adds `gradient`, `shadow`, `highlight`, `outline` and `opacity`. Widgets ease between hover, press and focus, and `animated` opts a node of your own in. `slider(value, options)` works a `Signal(float)`.

## Your own widgets

Call `widget(kind, role, style)`, or `begin_container` and `end_container`, and set what you need on the node: `pointer`, `focusable`, `text`, `paint`, `on_click` or `on_input`. A `paint` procedure takes `(ui, node)` and finds its data in `node.paint_data`. In a `.LEAF` node, a signal that `paint` or `measure` reads repaints or re-measures that node alone. A focusable widget that ends up with no size gets a warning once, which `#import "Extensions/UI"(DEBUG_WARNINGS = false)` turns off.

## GPU panes

`gpu_view(view_signal, options)` is a pane that shows a `WGPUTextureView` you render. `options.on_resize` gives its size in physical pixels, which is when to resize your render target, and `options.on_input` gives pointer and key events in pane coordinates; a drag keeps reporting outside the pane. Keep the texture alive while the signal holds its view, and call `refresh_gpu_view(node)` after rendering into it again.

To share the UI's device, make a `Gpu` with `create_gpu(window)`, pass it in `App_Options.gpu` and release it with `close(gpu)`.
