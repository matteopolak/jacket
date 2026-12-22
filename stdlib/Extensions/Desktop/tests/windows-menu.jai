// test: only(.WINDOWS) serial

// A menu on a real window: Windows opens the nested popup itself, the keyboard picks an entry in it, and shortcuts go
// through the accelerator table. Needs a desktop session.

#load "../module.jai";
WC :: #import "Window_Creation";

second_enabled := false;
opened: int;
grayed_while_open: bool;

second :: (action: u16) -> bool {
    return second_enabled;
}

VK_RETURN :: 0x0D;
VK_DOWN :: 0x28;

// Runs inside the menu's own loop: note what the popup shows, then pick its first entry, or leave.
popup: W.HMENU;
choose: bool;

on_timer :: (window: W.HWND, message: u32, id: u64, time: u32) #c_call {
    W.KillTimer(window, id);
    opened += 1;
    grayed_while_open = (W.GetMenuState(popup, 3, W.MF_BYCOMMAND) & W.MF_GRAYED) != 0;

    if choose {
        W.PostMessageW(window, W.WM_KEYDOWN, VK_DOWN, 0);
        W.PostMessageW(window, W.WM_KEYDOWN, VK_RETURN, 0);
    } else {
        W.EndMenu();
    }
}

open_popup :: (window: W.HWND) {
    W.SetForegroundWindow(window);
    assert(W.SetTimer(window, 1, 100, on_timer) != 0);
    W.TrackPopupMenu(popup, 0, 100, 100, 0, window);
    update_events();
}

press :: (window: W.HWND, key: u8) {
    state: [256] u8;
    state[W.VK_CONTROL] = 0x80;
    assert(W.SetKeyboardState(state.data) != 0);
    assert(W.PostMessageW(window, W.WM_KEYDOWN, key, 0) != 0);
    update_events();
    update_events();
    state[W.VK_CONTROL] = 0;
    assert(W.SetKeyboardState(state.data) != 0);
}

main :: () {
    window := WC.create_window(320, 200, "menu");

    assert(window != WT.INVALID_WINDOW);
    update_events();

    items := Menu_Item.[
        .{ menu = "File", title = "Open", action = 1, key = #char "O" },
        .{ menu = "File/Recent", title = "First", action = 2 },
        .{ menu = "File/Recent", title = "Second", action = 3, key = #char "S", enabled = second },
        .{ menu = "Edit", title = "Copy", action = 4 },
    ];

    menu := create_native_menu(window, items);

    assert(menu != null);
    assert(W.GetMenu(window) == cast(W.HMENU) menu.handle);
    assert(!create_native_menu(window, items), "one menu per window");

    file := W.GetSubMenu(menu.handle, 0);

    popup = W.GetSubMenu(file, 1);
    assert(file != null && popup != null);

    // Opening the nested popup runs the predicate, and the entry shows the answer.
    open_popup(window);
    assert(opened == 1, "the popup opened");
    assert(grayed_while_open);
    assert(poll_native_menu(menu) == 0);

    second_enabled = true;
    open_popup(window);
    assert(opened == 2 && !grayed_while_open);

    // Picking an entry with the keyboard queues its action.
    choose = true;
    open_popup(window);
    update_events();
    assert(opened == 3);
    action := poll_native_menu(menu);

    assert(action == 2, "picked %", action);
    assert(poll_native_menu(menu) == 0);

    // Shortcuts run their entry, unless the predicate says no.
    press(window, #char "O");
    assert(poll_native_menu(menu) == 1);
    press(window, #char "S");
    assert(poll_native_menu(menu) == 3);
    second_enabled = false;
    press(window, #char "S");
    assert(poll_native_menu(menu) == 0);

    assert(set_menu_item_checked(menu, 2, true));
    assert((W.GetMenuState(popup, 2, W.MF_BYCOMMAND) & W.MF_CHECKED) != 0);
    assert(set_menu_item_checked(menu, 2, false));
    assert((W.GetMenuState(popup, 2, W.MF_BYCOMMAND) & W.MF_CHECKED) == 0);

    destroy_native_menu(menu);
    assert(!W.GetMenu(window));
    close_window(window);
}

// Ours: Extensions/Desktop native menus on Win32
//= exit 0
