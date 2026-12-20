// Installs a menu on a native window; null for unsupported, invalid or failed creation. The application menu (About, Hide,
// Quit) is always part of it, named `name`, so a program that draws its own menus in the window still has Cmd+Q: with no
// `items` the menu is only that one.
create_native_menu :: (window: WT.Window_Type, items: [] Menu_Item, name := "") -> *Native_Menu {
    if !window || (items.count && !valid_menu(items)) || !Cocoa_Window.initialize_application() return null;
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

        // With automatic enabling, AppKit asks the target before it shows a menu or runs a shortcut.
        if Objc_Api.class_addMethod(target_class, Objc_Api.selector("validateMenuItem:"), cast(Objc_Api.IMP) validate_item, "c@:@") == 0 {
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
    app_name := ifx name.count then name else "Application";
    about_item := add_item(application_menu, tprint("About %", app_name), "", false);

    Cocoa_Window.argument_message(about_item, "setAction:", Objc_Api.selector("orderFrontStandardAboutPanel:"));
    Cocoa_Window.argument_message(about_item, "setTarget:", app);
    Cocoa_Window.argument_message(application_menu, "addItem:", Cocoa_Window.result_message(Objc_Api.objc_getClass("NSMenuItem"), "separatorItem", *void));

    hide_item := add_item(application_menu, tprint("Hide %", app_name), "h", false);

    Cocoa_Window.argument_message(hide_item, "setAction:", Objc_Api.selector("hide:"));
    Cocoa_Window.argument_message(hide_item, "setTarget:", app);
    Cocoa_Window.argument_message(application_menu, "addItem:", Cocoa_Window.result_message(Objc_Api.objc_getClass("NSMenuItem"), "separatorItem", *void));

    // Quit closes the key window, so the program's loop ends and cleans up as it does for the close button.
    quit_item := add_item(application_menu, tprint("Quit %", app_name), "q", false);

    Cocoa_Window.argument_message(quit_item, "setAction:", Objc_Api.selector("performClose:"));
    Cocoa_Window.release(application_menu);

    nodes := layout_menu(items);

    defer free_layout(nodes);

    // Menus are made first, so an entry can attach the submenu it names whatever order they were found in.
    handles: [..] *void;

    defer array_free(handles);
    array_add(*handles, menu.handle);

    for node, index: nodes if index > 0 {
        submenu := Cocoa_Window.result_message(Objc_Api.objc_getClass("NSMenu"), "new", *void);

        Cocoa_Window.argument_message(submenu, "setTitle:", Cocoa_Window.native_string(node.title));
        array_add(*handles, submenu);
    }

    track_items(menu, items);

    for node, index: nodes for entry : node.entries {
        parent := handles[index];

        if entry.submenu >= 0 {
            top := add_item(parent, nodes[entry.submenu].title, "", false);

            Cocoa_Window.argument_message(top, "setSubmenu:", handles[entry.submenu]);
            continue;
        }

        item := items[entry.item];

        if item.separator {
            Cocoa_Window.argument_message(parent, "addItem:", Cocoa_Window.result_message(Objc_Api.objc_getClass("NSMenuItem"), "separatorItem", *void));
            continue;
        }

        key: string;
        byte := item.key + 32;

        if item.key key = .{ 1, *byte };

        native := add_item(parent, item.title, key, true);

        Cocoa_Window.argument_message(native, "setTarget:", menu.target);
        Cocoa_Window.argument_message(native, "setTag:", cast(s64) item.action);
        mask: u64 = 1 << 20;
        if item.shift mask |= 1 << 17;

        Cocoa_Window.argument_message(native, "setKeyEquivalentModifierMask:", mask);
        if item.checked Cocoa_Window.argument_message(native, "setState:", cast(s64) 1);

        for *menu.states if it.action == item.action it.native = native;
    }

    // Each parent item keeps its submenu.
    for handles if it_index > 0 Cocoa_Window.release(it);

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

// Shows the entry's check mark: the NSMenuItem's state.
show_checked :: (menu: *Native_Menu, state: *Item_State) {
    if !state.native return;
    Cocoa_Window.argument_message(state.native, "setState:", cast(s64) ifx state.checked then 1 else 0);
}

validate_item :: (target: *void, selector: *void, item: *void) -> s8 #c_call {
    push_context,defer_pop;

    action := cast(u16) Cocoa_Window.result_message(item, "tag", s64);

    for menu: menus if menu.target == target return cast(s8) item_enabled(menu, action);

    return 1;
}

menu_action :: (target: *void, selector: *void, sender: *void) #c_call {
    push_context,defer_pop;

    for menu: menus if menu.target == target {
        queue_action(menu, cast(u16) Cocoa_Window.result_message(sender, "tag", s64));
        return;
    }
}

objc :: #library,system "objc"; @native(external)
desktop_send :: () #foreign objc "objc_msgSend";
