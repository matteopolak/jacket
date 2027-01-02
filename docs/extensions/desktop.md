# Desktop

`Extensions/Desktop` adds what a desktop app expects, such as native menus, file dialogs and input-method text, to windows made by `Window_Creation`. It's `@experimental`. Apps built with [UI](ui.md) don't call it: they set `App_Options.menus` and the app loop does the rest.

| Feature | macOS | Windows | Linux (X11) |
| --- | --- | --- | --- |
| Native menus | yes | yes | no: `create_native_menu` returns null |
| File dialogs | yes | yes | no: `UNSUPPORTED` |
| Text composition | yes | yes | yes, through the X input method |

## Menus

A menu is a flat list of `Menu_Item`, which `valid_menu` checks without needing a window:

```jai
#import "Basic";
#import "Extensions/Desktop";

has_changes :: (action: u16) -> bool { return false; }

ITEMS :: Menu_Item.[
    .{ menu = "File", title = "New", action = 1, key = #char "N" },
    .{ menu = "File/Open Recent", title = "notes.txt", action = 2 },
    .{ menu = "File", separator = true },
    .{ menu = "File", title = "Save", action = 3, key = #char "S", enabled = has_changes },
    .{ menu = "View", title = "Grid", action = 4, checked = true },
];

main :: () {
    print("% %\n", valid_menu(ITEMS), valid_menu(.[.{ menu = "File", title = "Zero" }]));
}
```

```text
true false
```

`menu` names the top-level menu, and a path such as `"File/Open Recent"` makes a submenu, placed where its first item appears. `action` is a unique nonzero id. `key` is an uppercase letter pressed with Cmd on macOS or Ctrl on Windows, and `shift` adds Shift. A `separator` takes no other fields. `checked` sets the initial mark; choosing an item doesn't toggle it, so call `set_menu_item_checked` when you act on it. `enabled` is called when the menu opens or the shortcut is pressed, and a disabled item's shortcut does nothing.

```jai fragment
menu := create_native_menu(window, ITEMS);   // null on Linux or for an invalid model
defer destroy_native_menu(menu);

while running {
    update_events();                          // instead of Input.update_window_events
    while action := poll_native_menu(menu) { ... }

    result := native_file_dialog(window, .OPEN);
    defer free(result.path);
    if result.status == .ACCEPTED open_file(result.path);
}
```

A click or shortcut queues the item's `action`, which `poll_native_menu` hands out one at a time.

## File dialogs

`native_file_dialog(window, kind, directory, name)` shows a modal `OPEN`, `SAVE` or `FOLDER` picker starting in `directory`. Free `Dialog_Result.path` even when it's empty. `CANCELLED` means the user said no, so don't follow it with a prompt of your own; `UNSUPPORTED` and `FAILED` mean you should offer one.

## Events

Call `update_events` instead of `Input.update_window_events`. It does the same and also delivers menu picks, scale changes and composition, which plain `Input` drops.

`wait_for_events(seconds)` sleeps until the system has an event or the time is up, and returns whether one is waiting. `watch_pointer(window)` makes the pointer moving over a window wake it; on Windows it returns false, so look at the pointer yourself.

## Scale and monitors

`get_pixel_scale(window)` returns the desktop scale (2 on a Retina display, 1.25 at 120 DPI). Window sizes and input coordinates stay in the window system's units, so use the scale for fonts and UI. To hear about changes, such as a window moving to another display, call `watch_pixel_scale(window)` once and check `scale_events` after each pump:

```jai fragment
watch_pixel_scale(window);
while running {
    update_events();
    if scale_events.count || get_window_resizes().count update_window(window);   // Simp
}
```

`get_monitors()` lists the monitors, primary first, with position, size, work area (without panels and the menu bar) and scale; release the list with `array_free`. `monitor_at(monitors, x, y)` finds the one under a point, and `get_window_rect` and `set_window_rect` read and move a window's content area.

## Cursor and closing

`set_mouse_cursor(window, cursor)` shows an arrow, I-beam, resize cursor or pointing hand over the window's content, and the shape stays until you change it.

`close_window(window)` destroys a window and drops its queued events, and programs listening to the window lifecycle hear about it as usual. Call `destroy_native_menu` first, both on the window's thread. Don't use the window afterwards. `detach_text_input` is for a window that outlives composition.

## Integrated title bar

`set_integrated_title_bar(window, hit)` makes the title bar part of your window's content and returns `Title_Insets`, the space the system's controls still take. Your `hit` procedure says what is at a point: `Window_Hit.CAPTION` where the window can be dragged, `MINIMIZE`, `MAXIMIZE` or `CLOSE` over buttons you draw, and `CLIENT` elsewhere. `window_action` performs those actions, and `resolve_window_hit` adds the resize edges to your answer.

On macOS the traffic lights stay on top of your content, and a double click on the caption zooms. On Windows you draw the buttons, the edges still resize, a `MAXIMIZE` point shows the Windows 11 snap layouts, and a press on it reaches you as a left click. On Linux the system keeps its title bar and the insets are zero.

## Text composition

`set_text_input_rect(window, enabled, x, y, height)` turns input-method text on and asks for the candidate window to appear at a caret, in window points from the top left. Turning it off cancels marked text. Each `update_events` fills `composition_events`, each with the index in `Input.events_this_frame` it comes before, so you can merge the two in order. Their text lasts until the next pump, and `cursor` is a byte offset, -1 for the end.

On Linux, text typed into a window with input on arrives as a committed composition event instead of `TEXT_INPUT`, while shortcuts and keys that make no text stay with `Input`. Whether you see text being composed, and where candidates appear, depends on the input method. With none installed, `set_text_input_rect` does nothing and text keeps arriving as `TEXT_INPUT`. The first use calls `setlocale(LC_CTYPE, "")`.
