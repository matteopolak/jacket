// test: only(.MACOS) serial

// The menu AppKit holds for a real window: its predicates answer AppKit's own validation, an item's action reaches the
// program, and a shortcut posted as a key event goes through the application's event queue.

#load "../module.jai";
WC :: #import "Window_Creation";

second_enabled := false;

second :: (action: u16) -> bool {
    return second_enabled;
}

at :: (menu: *void, index: s64) -> *void {
    return argument_result_message(menu, "itemAtIndex:", index, *void);
}

submenu :: (menu: *void, index: s64) -> *void {
    return result_message(at(menu, index), "submenu", *void);
}

press :: (window: *void, key: string) {
    Make :: #type (cls: *void, selector: Objc_Api.Selector, type: u64, location: Objc_Api.NSPoint, flags: u64, time: float64,
                   number: s64, graphics: *void, characters: *void, ignoring: *void, repeats: s8, code: u16) -> *void #c_call;
    make := cast(Make) desktop_send;
    text := Cocoa_Window.native_string(key);
    event := make(Objc_Api.objc_getClass("NSEvent"), Objc_Api.selector("keyEventWithType:location:modifierFlags:timestamp:windowNumber:context:characters:charactersIgnoringModifiers:isARepeat:keyCode:"),
                  10, .{}, 1 << 20, 0, result_message(window, "windowNumber", s64), null, text, text, 0, 0);

    assert(event != null);

    Post :: #type (app: *void, selector: Objc_Api.Selector, event: *void, at_start: s8) #c_call;
    post := cast(Post) desktop_send;
    app := result_message(Objc_Api.objc_getClass("NSApplication"), "sharedApplication", *void);

    post(app, Objc_Api.selector("postEvent:atStart:"), event, 0);

    update_events();
    update_events();
}

main :: () {
    pool := Cocoa_Window.autorelease_pool();

    defer Cocoa_Window.release(pool);

    window := WC.create_window(320, 200, "menu");

    assert(window != null);
    update_events();

    items := Menu_Item.[
        .{ menu = "File", title = "Open", action = 1, key = #char "O" },
        .{ menu = "File/Recent", title = "First", action = 2 },
        .{ menu = "File/Recent", title = "Second", action = 3, key = #char "S", enabled = second },
    ];

    menu := create_native_menu(window, items, "Menu test");

    assert(menu != null);
    assert(!create_native_menu(window, items), "one menu per application");

    file := submenu(menu.handle, 1);
    recent := submenu(file, 1);

    assert(file != null && recent != null);

    // AppKit asks the target when it brings a menu up to date.
    Cocoa_Window.void_message(recent, "update");
    assert(result_message(at(recent, 1), "isEnabled", s8) == 0);
    second_enabled = true;
    Cocoa_Window.void_message(recent, "update");
    assert(result_message(at(recent, 1), "isEnabled", s8) != 0);

    Cocoa_Window.argument_message(recent, "performActionForItemAtIndex:", cast(s64) 0);
    assert(poll_native_menu(menu) == 2);
    assert(poll_native_menu(menu) == 0);

    press(window, "o");
    assert(poll_native_menu(menu) == 1);
    press(window, "s");
    assert(poll_native_menu(menu) == 3);
    second_enabled = false;
    press(window, "s");
    assert(poll_native_menu(menu) == 0);

    assert(set_menu_item_checked(menu, 2, true));
    assert(result_message(at(recent, 0), "state", s64) == 1);
    assert(set_menu_item_checked(menu, 2, false));
    assert(result_message(at(recent, 0), "state", s64) == 0);

    destroy_native_menu(menu);
    assert(menus.count == 0);
    close_window(window);
}

// Ours: Extensions/Desktop native menus on AppKit
//= exit 0
