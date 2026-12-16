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

Only `update_events` sees these changes. The plain `Input` pump drops them.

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

`native_file_dialog(window, kind, directory, name)` runs a modal `OPEN`, `SAVE` or `FOLDER` picker. It uses NSOpenPanel and NSSavePanel on macOS, and the Unicode common dialogs and the shell folder browser on Windows.

- `Dialog_Result.path` is owned. Free it even when it is empty.
- `CANCELLED` means the user said no. Do not open a fallback prompt.
- `UNSUPPORTED` and `FAILED` mean you should offer a fallback.

## Events

`update_events` wraps `Input.update_window_events`. On macOS it filters AppKit's event retrieval for the length of the pump; on Windows it subclasses the window procedure; on Linux it sets a filter that `Input` offers each X11 event to, for the length of the pump. Programs that never import this module keep the plain `Input` behaviour.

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

## Changing it

- Platform code lives in `cocoa*.jai` and `windows*.jai`. `module.jai` holds the shared types and the Linux stubs, and `events.jai` the pump and composition queue. A new platform needs `create_native_menu`, `destroy_native_menu`, `native_file_dialog` and the text hooks behind the same signatures.
- Keep the module self-contained. It may not add public API to `Input`, `Window_Creation` or other non-Extensions modules. It hooks in from outside instead.
- `Native_Menu`'s fields are platform handles. Callers only pass the pointer around.
- Menu strings are borrowed only while `create_native_menu` runs.

Tests:

```sh
(cd stdlib/Extensions/Desktop && jacket test -j 3)
```

`tests/` covers menu validation and installation, the composition queue and Windows IMM32 decoding. The menu and IME tests need a desktop session; real input methods and native menu appearance cannot be checked headlessly. `stdlib/Extensions/UI/tests/native-menus.jai` and `composition.jai` cover the UI routing with synthetic events.
