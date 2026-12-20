# Desktop

`Extensions/Desktop` adds native menus, file dialogs and IME text input to windows made by `Window_Creation`. It is `@experimental`.

It works on macOS and Windows. On Linux, `create_native_menu` returns null and dialogs return `UNSUPPORTED`, so apps need shortcuts and in-app prompts. Text composition works on Linux through the X input method.

```jai
#import "Extensions/Desktop";

ITEMS :: Menu_Item.[
    .{menu = "File", title = "Open…", action = 1, key = #char "O"},
    .{menu = "File", title = "Save As…", action = 2, key = #char "S", shift = true},
];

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

Apps on [UI](ui.md) do not call this directly. Set `App_Options.menus` and the app loop creates the menu, pumps events and positions the IME.

## Pixel scale

`get_pixel_scale(window)` returns the desktop scale of a window as a multiple of 96 DPI: 2 on a Retina display, 1.25 at 120 DPI. Window sizes and input coordinates keep the window system's units; use the scale for fonts and UI. It works on macOS, Windows and Linux.

### Scale changes

`watch_pixel_scale(window)` reports a change of the window's scale in `scale_events`, filled by each `update_events`. Each `Scale_Event` has the window and the new scale, and a window has at most one per pump. Use it instead of reading `get_pixel_scale` every frame:

```jai
watch_pixel_scale(window);
while running {
    update_events();
    if scale_events.count || get_window_resizes().count update_window(window);   // Simp
}
```

- macOS: the window's backing-properties notification, sent when it moves to a display with another scale.
- Windows: `WM_DPICHANGED`.
- Linux: a change of the root window's `RESOURCE_MANAGER` property, which is where `Xft.dpi` lives. Xlib has one scale per screen, so a window never changes scale by moving. RandR is not used.

`watch_pointer(window)` makes the pointer entering, moving over and leaving a window wake `wait_for_events`; it returns false on Windows, and the program then looks at the pointer itself. `wait_for_events(seconds)` blocks until the system has an event or the time is up, so a program with nothing to draw sleeps between timers. On macOS it waits in the event queue, on Windows for a message of the thread, and on Linux for the X11 connection to become readable. It returns whether an event is waiting. `watch_pointer` works on macOS and X11; on Windows the program keeps looking at the pointer.

Only `update_events` sees these changes. The plain `Input` pump drops them.

## Monitors and window rectangles

`get_monitors()` lists the monitors, the primary first: position, size, work area (without panels and the menu bar) and scale. Release the array with `array_free`. `monitor_at(monitors, x, y)` finds the one holding a point.

`get_window_rect(window)` and `set_window_rect(window, x, y, w, h)` read and move the content area of a window, in the window system's units.

- Linux: XRandR (loaded at run time, so it is optional) and `_NET_WORKAREA`; without XRandR the root window is one monitor. X11 has one scale per screen.
- Windows: `EnumDisplayMonitors` with per-monitor DPI.
- macOS: `NSScreen`, with the y axis flipped to put the origin at the top left.

A window that moves to a monitor with another scale gets a `Scale_Event`, as in [Scale changes](#scale-changes). The [UI](ui.md) windows use this.

## Closing a window

`close_window(window)` closes a window made by `Window_Creation` on macOS, Windows and Linux. It detaches composition, ends the scale watch, drops queued events for the window and then destroys it, so programs that listen to the window lifecycle hear about it as on any other close. Call `destroy_native_menu` first, on the window thread. Closing twice is harmless on Linux; on Windows and macOS the window must not be used afterwards.

## Menus

`Menu_Item` is a flat entry:

- `menu` groups items into top-level menus. A path such as `"File/Open Recent"` makes a submenu, placed where its first item appears. Part names cannot be empty.
- `action` is a unique nonzero id.
- `key` is an uppercase letter: Cmd on macOS, Ctrl on Windows.
- `shift` adds Shift.
- `separator` draws a divider. It takes no title, action, key, check mark or predicate.
- `checked` shows a check mark at first. `set_menu_item_checked(menu, action, checked)` changes it and `is_menu_item_checked` reads it. Choosing an item does not toggle its mark; the program does that when it takes the action.
- `enabled` is a predicate, `(action: u16) -> bool`, run when the user opens the menu or presses the item's shortcut. A disabled item's shortcut does nothing. Without one the item is always enabled.

```jai
ITEMS :: Menu_Item.[
    .{menu = "File", title = "New", action = 1, key = #char "N"},
    .{menu = "File/Open Recent", title = "notes.txt", action = 2},
    .{menu = "File", separator = true},
    .{menu = "File", title = "Save", action = 3, key = #char "S", enabled = has_changes},
    .{menu = "View", title = "Grid", action = 4, checked = true},
];
```

`valid_menu` checks the model without a window server. A click or shortcut queues its `action`, and `poll_native_menu` takes them one at a time.

Linux has no native menus, so none of this applies there: `create_native_menu` still returns null.

macOS uses one NSMenu per application. Predicates answer AppKit's `validateMenuItem:`, so they run for a shortcut too. Windows uses a menu bar plus an accelerator table per window, runs predicates on `WM_INITMENUPOPUP` and before a key press is looked up, translated before `TranslateMessage`, so a consumed shortcut is not also a key press.

## File dialogs

`native_file_dialog(window, kind, directory, name)` runs a modal `OPEN`, `SAVE` or `FOLDER` picker. It uses NSOpenPanel and NSSavePanel on macOS, and the Unicode common dialogs and the shell folder browser on Windows. `directory` is the folder the dialog opens in; the Windows folder browser selects it when it opens.

- `Dialog_Result.path` is owned. Free it even when it is empty.
- `CANCELLED` means the user said no. Do not open a fallback prompt.
- `UNSUPPORTED` and `FAILED` mean you should offer a fallback.

## Events

`update_events` wraps `Input.update_window_events`. On macOS it replaces AppKit's event retrieval once and filters it only for the length of the pump; on Windows it subclasses the window procedure; on Linux it sets a filter that `Input` offers each X11 event to, for the length of the pump. Programs that never import this module keep the plain `Input` behaviour.

## Mouse cursor

`set_mouse_cursor(window, cursor)` shows an arrow, an I-beam, a horizontal or vertical resize cursor or a pointing hand over the content of a window. `get_mouse_cursor(window)` returns the last shape set. Call it when the wanted shape changes; the shape stays across pointer moves.

- macOS: a cursor rectangle over the content view, which AppKit re-applies as the pointer moves.
- Windows: the window answers `WM_SETCURSOR` over its client area.
- Linux: the X11 window cursor.

[UI](ui.md) sets it from the node under the pointer: a node's own `cursor`, else a hand for any node with `on_click` or `on_double_click`.

## Integrated title bar

`set_integrated_title_bar(window, hit)` makes the title bar part of the window's content and returns a `Title_Insets` with the space the system's controls take. `hit` answers `Window_Hit.CAPTION` for the part that drags the window, `MAXIMIZE`, `MINIMIZE` or `CLOSE` over the program's own buttons, and `CLIENT` elsewhere.

- macOS: the content view runs under a transparent title bar with no title, and the traffic lights stay on top. A press on the caption drags the window and a double click zooms it. `left` is the width the traffic lights take.
- Windows: the frame goes into the client area, keeping its shadow. The window answers `WM_NCCALCSIZE` and `WM_NCHITTEST`, so the caption drags, the edges resize and a `MAXIMIZE` point shows the Windows 11 snap layouts. The program draws the buttons and runs them through `window_action`. Hover reaches the UI through its pointer polling, and a press and release on the maximize button (non-client messages) are sent on as a left click, so it highlights and acts like the others and the snap layouts still show.
- Linux: the system keeps its title bar and the insets are zero.

`window_action(window, action)` minimizes, maximizes or restores, and closes a window. `resolve_window_hit` combines the resize edges with the program's answer.

## Text composition

`set_text_input_rect(window, enabled, x, y, height)` turns IME input on and places the candidate window at a caret, in top-left window points. Turning it off cancels marked text.

- Each `update_events` fills `composition_events`. Each is tagged with the `Input.events_this_frame` index it comes before, so callers can merge the two streams in order.
- Text is owned until the next pump.
- `cursor` is a UTF-8 byte offset, and `-1` is the end.
- Callbacks that fire between pumps wait in a queue.
- macOS swaps the content view's class for one that implements NSTextInputClient. Windows reads IMM32.
- Linux uses the X input method (XIM) that Xlib opens, and the same events. Text typed into a window with text input on is a committed event, and `Input` does not also see it as TEXT_INPUT. Shortcuts (Ctrl, Alt or the logo key held) and keys that make no text, such as BackSpace and the arrows, stay with `Input`.
  - When the input method can call the program back, the preedit is reported as it changes. When it only offers finished text, as Xlib's built-in method does, dead keys and compose sequences still commit but there is no preedit.
  - The first use calls `setlocale(LC_CTYPE, "")`, which Xlib needs to decode text. With no input method on the machine, `set_text_input_rect` does nothing and typed text keeps arriving as TEXT_INPUT.
  - The candidate list's position is the input method's decision. The caret given to `set_text_input_rect` is passed on as the spot, which only some input methods use.

## Teardown

Before destroying the window, call `destroy_native_menu`, then `close_window(window)`, both on the window thread. Closing detaches text input, which restores the original view class or window procedure and frees the window's queued text. `detach_text_input` alone is still available when the window outlives the text service.

## Requirements

`Window_Type` and `Input`.

- macOS: the internal Cocoa window bindings and the Objective-C runtime (AppKit).
- Windows: `Windows`, `Windows_Utf8`, and user32, comdlg32, shell32, ole32 and imm32.
