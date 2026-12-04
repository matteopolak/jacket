// Installs a menu on a native window; null for unsupported, invalid or failed creation.
create_native_menu :: (window: WT.Window_Type, items: [] Menu_Item) -> *Native_Menu {
    if !window || !items.count || !valid_menu(items) || !Cocoa_Window.initialize_application() return null;
    // AppKit has one application menu; replacing a live installation would leave stale targets.
    if menus.count return null;

    pool := Cocoa_Window.autorelease_pool();

    defer Cocoa_Window.release(pool);

    if !target_class {
        target_class = Objc_Api.objc_allocateClassPair(Objc_Api.objc_getClass("NSObject"), "JacketDesktopMenuTarget", 0);
        if !target_class return null;

        if Objc_Api.class_addMethod(target_class, Objc_Api.selector("menuAction:"), cast(Objc_Api.IMP) menu_action, "v@:@") == 0 {
            Objc_Api.objc_disposeClassPair(target_class);
            target_class = null;
            return null;
        }

        Objc_Api.objc_registerClassPair(target_class);
    }

    menu := New(Native_Menu);
    menu.window = window;
    menu.handle = Cocoa_Window.result_message(Objc_Api.objc_getClass("NSMenu"), "new", *void);
    menu.target = Cocoa_Window.result_message(target_class, "new", *void);
    // Preserve the previous application menu until this installation is removed.
    app := Cocoa_Window.result_message(Objc_Api.objc_getClass("NSApplication"), "sharedApplication", *void);

    menu.previous = Cocoa_Window.result_message(app, "mainMenu", *void);
    Cocoa_Window.void_message(menu.previous, "retain");
    // AppKit reserves the first submenu for the application; keep File as a real File menu.
    application_menu := Cocoa_Window.result_message(Objc_Api.objc_getClass("NSMenu"), "new", *void);
    application_item := add_item(menu.handle, "Application", "", false);

    Cocoa_Window.argument_message(application_item, "setSubmenu:", application_menu);
    hide_item := add_item(application_menu, "Hide", "h", false);

    Cocoa_Window.argument_message(hide_item, "setAction:", Objc_Api.selector("hide:"));
    Cocoa_Window.argument_message(hide_item, "setTarget:", app);
    Cocoa_Window.release(application_menu);

    for item, index: items {
        // Group by title, including non-adjacent entries.
        seen := false;
        for earlier: 0..index - 1 if items[earlier].menu == item.menu seen = true;
        if seen continue;

        submenu := Cocoa_Window.result_message(Objc_Api.objc_getClass("NSMenu"), "new", *void);

        Cocoa_Window.argument_message(submenu, "setTitle:", Cocoa_Window.native_string(item.menu));
        Cocoa_Window.argument_message(submenu, "setAutoenablesItems:", cast(s8) 0);
        top := add_item(menu.handle, item.menu, "", false);

        Cocoa_Window.argument_message(top, "setSubmenu:", submenu);

        for entry: items if entry.menu == item.menu {
            key: string;
            byte := entry.key + 32;

            if entry.key key = .{ 1, *byte };

            native := add_item(submenu, entry.title, key, true);

            Cocoa_Window.argument_message(native, "setTarget:", menu.target);
            Cocoa_Window.argument_message(native, "setTag:", cast(s64) entry.action);
            mask: u64 = 1 << 20;
            if entry.shift mask |= 1 << 17;

            Cocoa_Window.argument_message(native, "setKeyEquivalentModifierMask:", mask);
        }

        Cocoa_Window.release(submenu);
    }

    register_menu(menu);
    Cocoa_Window.argument_message(app, "setMainMenu:", menu.handle);

    return menu;
}

// Removes a menu before window destruction and frees its resources.
destroy_native_menu :: (menu: *Native_Menu) {
    if !menu return;

    app := Cocoa_Window.result_message(Objc_Api.objc_getClass("NSApplication"), "sharedApplication", *void);

    Cocoa_Window.argument_message(app, "setMainMenu:", menu.previous);
    Cocoa_Window.release(menu.previous);
    Cocoa_Window.release(menu.handle);
    Cocoa_Window.release(menu.target);
    unregister_menu(menu);
}

// Runs a modal file/folder picker. The returned UTF-8 path is owned; free it after use.
native_file_dialog :: (window: WT.Window_Type, kind: Dialog_Kind, directory: string = "", name: string = "") -> Dialog_Result {
    if !Cocoa_Window.initialize_application() return .{ status = .FAILED };

    pool := Cocoa_Window.autorelease_pool();

    defer Cocoa_Window.release(pool);
    panel: *void;

    if kind == .SAVE {
        panel = Cocoa_Window.result_message(Objc_Api.objc_getClass("NSSavePanel"), "savePanel", *void);
        if name.count Cocoa_Window.argument_message(panel, "setNameFieldStringValue:", Cocoa_Window.native_string(name));
    } else {
        panel = Cocoa_Window.result_message(Objc_Api.objc_getClass("NSOpenPanel"), "openPanel", *void);
        Cocoa_Window.argument_message(panel, "setCanChooseFiles:", cast(s8) (kind == .OPEN));
        Cocoa_Window.argument_message(panel, "setCanChooseDirectories:", cast(s8) (kind == .FOLDER));
        Cocoa_Window.argument_message(panel, "setAllowsMultipleSelection:", cast(s8) 0);
    }

    if !panel return .{ status = .FAILED };

    if directory.count {
        url := Cocoa_Window.argument_result_message(Objc_Api.objc_getClass("NSURL"), "fileURLWithPath:", Cocoa_Window.native_string(directory), *void);
        Cocoa_Window.argument_message(panel, "setDirectoryURL:", url);
    }

    response := Cocoa_Window.result_message(panel, "runModal", s64);
    if response != 1 return .{ status = .CANCELLED };

    url := Cocoa_Window.result_message(panel, "URL", *void);
    path := Cocoa_Window.result_message(url, "path", *void);
    bytes := Cocoa_Window.result_message(path, "UTF8String", *u8);

    if !bytes return .{ status = .FAILED };

    return .{ status = .ACCEPTED, path = copy_string(to_string(bytes)) };
}

#scope_module
Cocoa_Window :: #import "internal/window/cocoa";
Objc_Api :: #import "internal/bindings/objc-api";

target_class: Objc_Api.Class;

add_item :: (menu: *void, title: string, key: string, action: bool) -> *void {
    Send :: #type (receiver: *void, selector: Objc_Api.Selector, title: *void, action: Objc_Api.Selector, key: *void) -> *void #c_call;
    send := cast(Send) desktop_send;
    selector: Objc_Api.Selector;

    if action selector = Objc_Api.selector("menuAction:");

    return send(menu, Objc_Api.selector("addItemWithTitle:action:keyEquivalent:"), Cocoa_Window.native_string(title), selector, Cocoa_Window.native_string(key));
}

menu_action :: (target: *void, selector: *void, sender: *void) #c_call {
    push_context, defer_pop;

    for menu: menus if menu.target == target {
        queue_action(menu, cast(u16) Cocoa_Window.result_message(sender, "tag", s64));
        return;
    }
}

objc :: #library,system "objc"; @native(external)
desktop_send :: () #foreign objc "objc_msgSend";
