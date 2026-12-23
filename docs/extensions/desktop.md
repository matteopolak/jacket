# Desktop

`Extensions/Desktop` adds native menus, file dialogs, text composition and the rest of what a desktop app expects to windows made by `Window_Creation`. It's `@experimental`. Menus and dialogs work on macOS and Windows; on Linux `create_native_menu` returns null and dialogs return `UNSUPPORTED`, so an app needs its own shortcuts and prompts, while composition works there through the X input method. Apps on [UI](ui.md) don't call any of this: they set `App_Options.menus` and the app loop creates the menu, pumps events and places the input method.

## Menus

A menu is a flat list of `Menu_Item`, which `valid_menu` can check without a window server:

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

`menu` groups items into top-level menus, and a path such as `"File/Open Recent"` makes a submenu placed where its first item appears, with no empty part names. `action` is a unique nonzero id, `key` an uppercase letter pressed with Cmd on macOS or Ctrl on Windows, and `shift` adds Shift. A `separator` draws a divider and takes nothing else. `checked` shows a mark at first, which `set_menu_item_checked` changes and `is_menu_item_checked` reads; choosing an item doesn't toggle it, so the program does when it takes the action. `enabled`, a `(action: u16) -> bool`, runs when the user opens the menu or presses the shortcut, and a disabled item's shortcut does nothing.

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

A click or shortcut queues its `action`, and `poll_native_menu` takes them one at a time. macOS has one NSMenu per application, whose `validateMenuItem:` runs predicates, shortcuts included. Windows has a menu bar and accelerator table per window, running predicates on `WM_INITMENUPOPUP` and before a key press is looked up, before `TranslateMessage`, so a consumed shortcut isn't also a key press.

## File dialogs

`native_file_dialog(window, kind, directory, name)` runs a modal `OPEN`, `SAVE` or `FOLDER` picker: NSOpenPanel and NSSavePanel on macOS, the Unicode common dialogs and shell folder browser on Windows, opening in `directory`. `Dialog_Result.path` is yours to free even when empty. `CANCELLED` means the user said no, so don't follow it with a fallback prompt, while `UNSUPPORTED` and `FAILED` mean you should offer one.

## Events

`update_events` wraps `Input.update_window_events`, which is the only way to get the changes below, since the plain `Input` pump drops them. On macOS it replaces AppKit's event retrieval once and filters it only during the pump, on Windows it subclasses the window procedure and on Linux it sets a filter that `Input` offers each X11 event to during the pump, so programs that never import this module keep plain `Input` behaviour.

`wait_for_events(seconds)` blocks until the system has an event or the time is up and returns whether one is waiting, so a program with nothing to draw sleeps between timers: on macOS in the event queue, on Windows for a thread message and on Linux for the X11 connection to be readable. `watch_pointer(window)` makes the pointer entering, moving over and leaving a window wake it, on macOS and X11; it returns false on Windows, where the program looks at the pointer itself.

## Scale and monitors

`get_pixel_scale(window)` returns the desktop scale as a multiple of 96 DPI (2 on a Retina display, 1.25 at 120 DPI). Window sizes and input coordinates stay in the window system's units, so use the scale for fonts and UI. Rather than reading it every frame, call `watch_pixel_scale(window)` and look at `scale_events` after each pump, at most one per window:

```jai fragment
watch_pixel_scale(window);
while running {
    update_events();
    if scale_events.count || get_window_resizes().count update_window(window);   // Simp
}
```

macOS raises it from the window's backing-properties notification when the window moves to a display of another scale, Windows from `WM_DPICHANGED`, and Linux from a change to the root window's `RESOURCE_MANAGER` property where `Xft.dpi` lives, since Xlib has one scale per screen (RandR isn't used for it).

`get_monitors()` lists the monitors, the primary first, with position, size, work area (without panels and menu bar) and scale, to release with `array_free`, and `monitor_at(monitors, x, y)` finds the one holding a point. `get_window_rect` and `set_window_rect` read and move a window's content area. Linux uses XRandR, loaded at run time and so optional (without it the root window is one monitor), and `_NET_WORKAREA`; Windows uses `EnumDisplayMonitors` with per-monitor DPI; macOS uses `NSScreen` with the y axis flipped to put the origin at the top left.

## Cursor and closing

`set_mouse_cursor(window, cursor)` shows an arrow, I-beam, horizontal or vertical resize cursor or pointing hand over a window's content and `get_mouse_cursor` returns the last one set. Call it when the wanted shape changes, since it persists across pointer moves: a cursor rectangle on macOS, `WM_SETCURSOR` on Windows and the X11 window cursor on Linux. [UI](ui.md) sets it from the node under the pointer, the node's own `cursor` or a hand for one with `on_click` or `on_double_click`.

`close_window(window)` detaches composition, ends the scale watch, drops the window's queued events and destroys it, so programs listening to the window lifecycle hear about it as for any other close. Call `destroy_native_menu` first, both on the window thread. Closing twice is harmless on Linux; on Windows and macOS don't use the window afterwards. `detach_text_input` alone is there for a window that outlives the text service.

## Integrated title bar

`set_integrated_title_bar(window, hit)` makes the title bar part of the window's content and returns a `Title_Insets` with the space the system's controls take. `hit` answers what is at a point: `Window_Hit.CAPTION` for the part that drags the window, `MAXIMIZE`, `MINIMIZE` or `CLOSE` over your own buttons and `CLIENT` elsewhere. `window_action(window, action)` minimizes, maximizes or restores, and closes, and `resolve_window_hit` combines the resize edges with your answer.

On macOS the content view runs under a transparent, untitled title bar with the traffic lights on top, whose width is `left`, and a press on the caption drags the window while a double click zooms it. On Windows the frame moves into the client area and keeps its shadow, the window answering `WM_NCCALCSIZE` and `WM_NCHITTEST`, so the caption drags, the edges resize and a `MAXIMIZE` point shows the Windows 11 snap layouts. Your program draws the buttons, and since the maximize button's press and release arrive as non-client messages, they're passed on as a left click so it highlights and acts like the others. On Linux the system keeps its title bar and the insets are zero.

## Text composition

`set_text_input_rect(window, enabled, x, y, height)` turns input-method text on and places the candidate window at a caret, in window points from the top left, and turning it off cancels marked text. Each `update_events` fills `composition_events`, each tagged with the `Input.events_this_frame` index it comes before so the two streams can be merged in order. Their text is owned until the next pump, `cursor` is a UTF-8 byte offset with -1 for the end, and callbacks that fire between pumps wait in a queue.

macOS swaps the content view's class for one that implements NSTextInputClient, and Windows reads IMM32. Linux uses the input method Xlib opens (XIM): text typed into a window with input on arrives as a committed event instead of `TEXT_INPUT`, while shortcuts (Ctrl, Alt or the logo key held) and keys that make no text, such as BackSpace and the arrows, stay with `Input`. A preedit is reported as it changes when the input method can call back, and one that only offers finished text, like Xlib's built-in method, still commits dead keys and compose sequences. The first use calls `setlocale(LC_CTYPE, "")`, which Xlib needs to decode text. With no input method on the machine `set_text_input_rect` does nothing and text keeps arriving as `TEXT_INPUT`. Where the candidate list appears is the input method's decision, and only some use the caret you give.

The module needs `Window_Type` and `Input`, plus the Cocoa window bindings and the Objective-C runtime on macOS, and `Windows`, `Windows_Utf8`, user32, comdlg32, shell32, ole32 and imm32 on Windows.
