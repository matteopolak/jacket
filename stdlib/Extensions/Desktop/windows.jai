// Installs a menu on a native window; null for unsupported, invalid or failed creation.
create_native_menu :: (window: WT.Window_Type, items: [] Menu_Item, name := "") -> *Native_Menu {
    if !window || !items.count || !valid_menu(items) return null;
    for installed: menus if installed.window == window return null;

    menu := New(Native_Menu);
    menu.window = window;
    accelerators: [..] W.ACCEL;

    defer array_free(accelerators);

    nodes := layout_menu(items);

    defer free_layout(nodes);

    // Every menu is made before any entry is added, so an entry can attach the submenu it names.
    handles: [..] W.HMENU;
    attached: [..] bool;

    defer array_free(handles);
    defer array_free(attached);

    for nodes {
        created := ifx it_index == 0 then W.CreateMenu() else W.CreatePopupMenu();

        array_add(*handles, created);
        array_add(*attached, it_index == 0);

        if !created {
            discard_menus(handles, attached);
            free(menu);
            return null;
        }
    }

    handle := handles[0];

    menu.handle = handle;
    track_items(menu, items);

    for node, index: nodes for entry : node.entries {
        parent := handles[index];
        ok := false;

        if entry.submenu >= 0 {
            title := Text.to_utf16(nodes[entry.submenu].title);

            defer free(title);

            ok = title && W.AppendMenuW(parent, W.MF_POPUP, cast(u64) handles[entry.submenu], title) != 0;
            if ok attached[entry.submenu] = true;
        } else if items[entry.item].separator {
            ok = W.AppendMenuW(parent, W.MF_SEPARATOR, 0, null) != 0;
        } else {
            entry_item := items[entry.item];
            label := entry_item.title;

            if entry_item.key label = tprint("%\tCtrl+%%", label, ifx entry_item.shift then "Shift+" else "", string.{ 1, *entry_item.key });

            wide := Text.to_utf16(label);

            defer free(wide);

            ok = wide && W.AppendMenuW(parent, ifx entry_item.checked then W.MF_CHECKED else 0, entry_item.action, wide) != 0;

            if ok {
                for *menu.states if it.action == entry_item.action it.parent = parent;

                if entry_item.key array_add(*accelerators, .{ fVirt = cast(u8) (W.FVIRTKEY | W.FCONTROL | (ifx entry_item.shift then W.FSHIFT else 0)), key = entry_item.key, cmd = entry_item.action });
            }
        }

        if !ok {
            discard_menus(handles, attached);
            free_states(menu);
            free(menu);
            return null;
        }
    }

    if accelerators.count {
        menu.accelerators = W.CreateAcceleratorTableW(accelerators.data, cast(s32) accelerators.count);
        if !menu.accelerators {
            W.DestroyMenu(handle);
            free_states(menu);
            free(menu);
            return null;
        }
    }

    menu.previous = W.GetMenu(window);

    if W.SetMenu(window, handle) == 0 {
        if menu.accelerators W.DestroyAcceleratorTable(menu.accelerators);

        W.DestroyMenu(handle);
        free_states(menu);
        free(menu);

        return null;
    }

    if !install_window_hook(window) {
        W.SetMenu(window, menu.previous);
        W.DestroyMenu(handle);
        if menu.accelerators W.DestroyAcceleratorTable(menu.accelerators);

        free_states(menu);
        free(menu);

        return null;
    }

    register_menu(menu);
    W.DrawMenuBar(window);

    return menu;
}

// Removes a menu before window destruction and frees its resources.
destroy_native_menu :: (menu: *Native_Menu) {
    if !menu return;

    W.SetMenu(menu.window, menu.previous);
    W.DrawMenuBar(menu.window);
    W.DestroyMenu(menu.handle);
    if menu.accelerators W.DestroyAcceleratorTable(menu.accelerators);

    unregister_menu(menu);
}

// Destroys the menus a failed creation made: those inside the menu bar go with it, the others one by one.
discard_menus :: (handles: [] W.HMENU, attached: [] bool) {
    for handles if it && it_index > 0 && !attached[it_index] W.DestroyMenu(it);
    if handles[0] W.DestroyMenu(handles[0]);
}

// Runs the predicates, so the entries a menu shows, or a shortcut would run, are enabled as the program says. `popup`
// limits it to the entries of one menu; null runs every predicate.
refresh_enabled :: (menu: *Native_Menu, popup: W.HMENU) {
    for state: menu.states if state.enabled && (!popup || state.parent == popup) {
        W.EnableMenuItem(state.parent, state.action, cast(u32) (W.MF_BYCOMMAND | ifx state.enabled(state.action) then W.MF_ENABLED else W.MF_GRAYED));
    }
}

// Shows the entry's check mark in its popup menu.
show_checked :: (menu: *Native_Menu, state: *Item_State) {
    if !state.parent return;
    W.CheckMenuItem(state.parent, state.action, cast(u32) (W.MF_BYCOMMAND | ifx state.checked then W.MF_CHECKED else W.MF_UNCHECKED));
}

// Called before TranslateMessage; consumed accelerators must not also become keyboard/text input.
translate_accelerator :: (message: *W.MSG) -> bool {
    for menu: menus if message.hwnd == menu.window && menu.accelerators {
        // A disabled entry's shortcut does nothing, so the entries are brought up to date before a key is looked up.
        if message.message == W.WM_KEYDOWN || message.message == W.WM_SYSKEYDOWN refresh_enabled(menu, null);
        if W.TranslateAcceleratorW(menu.window, menu.accelerators, message) != 0 return true;
    }

    return false;
}

// WM_COMMAND carries a menu/accelerator ID in LOWORD; controls have a nonzero lParam.
menu_command :: (window: W.HWND, command: u64, control: s64) -> bool {
    if control != 0 return false;

    for menu: menus if menu.window == window {
        queue_action(menu, cast(u16) Native_Fields.low_word(command));
        return true;
    }

    return false;
}

// Runs a modal file/folder picker. The returned UTF-8 path is owned; free it after use.
native_file_dialog :: (window: WT.Window_Type, kind: Dialog_Kind, directory: string = "", name: string = "") -> Dialog_Result {
    buffer: [32768] u16;

    if kind == .FOLDER {
        // The shell browser avoids requiring COM interface bindings or changing apartment state. It has no start folder
        // of its own: the callback selects `directory` once the dialog is up.
        start := Text.to_utf16(directory);

        defer free(start);
        if !start return .{ status = .FAILED };

        browse: W.BROWSEINFOW;
        browse.hwndOwner = window;
        browse.pszDisplayName = buffer.data;
        browse.ulFlags = W.BIF_RETURNONLYFSDIRS;

        if directory.count {
            browse.lpfn = select_start_folder;
            browse.lParam = cast,force(W.LPARAM) start;
        }

        pidl := W.SHBrowseForFolderW(*browse);
        if !pidl return .{ status = .CANCELLED };

        defer win_free_task(pidl);
        if W.SHGetPathFromIDListEx(pidl, buffer.data, cast(u32) buffer.count, 0) == 0 return .{ status = .FAILED };
    } else {
        initial := Text.to_utf16(directory);

        defer free(initial);
        suggested := Text.to_utf16(name);

        defer free(suggested);
        if !initial || !suggested return .{ status = .FAILED };

        i := 0;
        while suggested[i] && i < buffer.count - 1 {
            buffer[i] = suggested[i];
            i += 1;
        }

        if suggested[i] return .{ status = .FAILED };

        options: W.OPENFILENAMEW;
        options.lStructSize = size_of(W.OPENFILENAMEW);
        options.hwndOwner = window;
        options.lpstrFile = buffer.data;
        options.nMaxFile = cast(u32) buffer.count;
        options.lpstrInitialDir = initial;
        options.Flags = 0x00080000 | 0x00000008 | 0x00000800; // EXPLORER, NOCHANGEDIR, PATHMUSTEXIST
        success: W.BOOL;

        if kind == .SAVE {
            options.Flags |= 0x00000002; // OVERWRITEPROMPT
            success = W.GetSaveFileNameW(*options);
        } else {
            options.Flags |= 0x00001000; // FILEMUSTEXIST
            success = W.GetOpenFileNameW(*options);
        }

        if success == 0 return .{ status = ifx W.CommDlgExtendedError() == 0 then .CANCELLED else .FAILED };
    }

    path, ok := Text.from_utf16(buffer.data);

    return .{ status = ifx ok then .ACCEPTED else .FAILED, path = path };
}

#scope_module
W :: #import "internal/bindings/windows-api/user";
Native_Fields :: #import "internal/input/native-fields";
Input_Hooks :: #import "internal/input/windows-hooks";
Text :: #import "internal/files/windows-text";

Windows_Profile :: #import "internal/bindings/windows-api/profile";

win_free_task :: Windows_Profile.CoTaskMemFree;

// The folder browser's callback: when the dialog opens, select the folder `data` points to (UTF-16, zero ended).
select_start_folder :: (window: W.HWND, message: u32, parameter: W.LPARAM, data: W.LPARAM) -> s32 #c_call {
    if message == W.BFFM_INITIALIZED && data != 0 W.SendMessageW(window, W.BFFM_SETSELECTIONW, 1, data);

    return 0;
}
