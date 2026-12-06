// Installs a menu on a native window; null for unsupported, invalid or failed creation.
create_native_menu :: (window: WT.Window_Type, items: [] Menu_Item) -> *Native_Menu {
    if !window || !items.count || !valid_menu(items) return null;
    for installed: menus if installed.window == window return null;

    handle := W.CreateMenu();
    if !handle return null;

    menu := New(Native_Menu);
    menu.window = window;
    menu.handle = handle;
    accelerators: [..] W.ACCEL;

    defer array_free(accelerators);

    for item, index: items {
        seen := false;
        for earlier: 0..index - 1 if items[earlier].menu == item.menu seen = true;
        if seen continue;

        submenu := W.CreatePopupMenu();
        title := Text.to_utf16(item.menu);

        defer free(title);

        if !submenu || !title || W.AppendMenuW(handle, W.MF_POPUP, cast(u64) submenu, title) == 0 {
            if submenu W.DestroyMenu(submenu);
            W.DestroyMenu(handle);
            free(menu);
            return null;
        }

        for entry: items if entry.menu == item.menu {
            label := entry.title;
            if entry.key label = tprint("%\tCtrl+%%", label, ifx entry.shift then "Shift+" else "", string.{ 1, *entry.key });

            wide := Text.to_utf16(label);

            defer free(wide);

            if !wide || W.AppendMenuW(submenu, 0, entry.action, wide) == 0 {
                W.DestroyMenu(handle);
                free(menu);
                return null;
            }

            if entry.key array_add(*accelerators, .{ fVirt = cast(u8) (W.FVIRTKEY | W.FCONTROL | (ifx entry.shift then W.FSHIFT else 0)), key = entry.key, cmd = entry.action });
        }
    }

    if accelerators.count {
        menu.accelerators = W.CreateAcceleratorTableW(accelerators.data, cast(s32) accelerators.count);
        if !menu.accelerators {
            W.DestroyMenu(handle);
            free(menu);
            return null;
        }
    }

    menu.previous = W.GetMenu(window);

    if W.SetMenu(window, handle) == 0 {
        if menu.accelerators W.DestroyAcceleratorTable(menu.accelerators);
        W.DestroyMenu(handle);
        free(menu);
        return null;
    }

    if !install_window_hook(window) {
        W.SetMenu(window, menu.previous);
        W.DestroyMenu(handle);
        if menu.accelerators W.DestroyAcceleratorTable(menu.accelerators);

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

// Called before TranslateMessage; consumed accelerators must not also become keyboard/text input.
translate_accelerator :: (message: *W.MSG) -> bool {
    for menu: menus if message.hwnd == menu.window && menu.accelerators {
        if W.TranslateAcceleratorW(menu.window, menu.accelerators, message) != 0 return true;
    }

    return false;
}

// WM_COMMAND carries a menu/accelerator ID in LOWORD; controls have a nonzero lParam.
menu_command :: (window: W.HWND, command: u64, control: s64) -> bool {
    if control != 0 return false;

    for menu: menus if menu.window == window {
        queue_action(menu, cast(u16) (command & 0xffff));
        return true;
    }

    return false;
}

// Runs a modal file/folder picker. The returned UTF-8 path is owned; free it after use.
native_file_dialog :: (window: WT.Window_Type, kind: Dialog_Kind, directory: string = "", name: string = "") -> Dialog_Result {
    buffer: [32768] u16;

    if kind == .FOLDER {
        // The shell browser avoids requiring COM interface bindings or changing apartment state.
        browse: W.BROWSEINFOW;
        browse.hwndOwner = window;
        browse.pszDisplayName = buffer.data;
        browse.ulFlags = W.BIF_RETURNONLYFSDIRS;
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
W :: #import "Windows";
Text :: #import "internal/files/windows-text";

ole32 :: #library,system "ole32"; @native(external)
win_free_task :: (memory: *void) #foreign ole32 "CoTaskMemFree";
