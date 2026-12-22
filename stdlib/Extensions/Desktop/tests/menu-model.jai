// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs a native desktop, which Android, iOS and wasm do not have")

#load "../module.jai";

noop :: (action: u16) -> bool {
    return true;
}

main :: () {
    // A separator carries nothing but its menu.
    items := Menu_Item.[
        .{ menu = "File", title = "New", action = 1 },
        .{ menu = "File", separator = true },
        .{ menu = "File", title = "Quit", action = 2 },
    ];

    assert(valid_menu(items));
    items[1].title = "x";
    assert(!valid_menu(items), "a separator has no title");
    items[1].title = "";
    items[1].action = 3;
    assert(!valid_menu(items), "a separator has no action");
    items[1].action = 0;
    items[1].key = #char "S";
    assert(!valid_menu(items), "a separator has no shortcut");
    items[1].key = 0;
    items[1].checked = true;
    assert(!valid_menu(items), "a separator has no check mark");
    items[1].checked = false;
    items[1].enabled = noop;
    assert(!valid_menu(items), "a separator has no predicate");
    items[1].enabled = null;
    assert(valid_menu(items));

    // Two separators in a row are fine; the same action twice is not.
    both := Menu_Item.[
        .{ menu = "File", separator = true },
        .{ menu = "File", separator = true },
        .{ menu = "File", title = "A", action = 1 },
    ];

    assert(valid_menu(both));

    // Submenu paths separate their parts with `/`, none of which may be empty.
    paths := Menu_Item.[.{ menu = "File/Open Recent", title = "a.txt", action = 1 }];

    assert(valid_menu(paths));
    paths[0].menu = "/File";
    assert(!valid_menu(paths));
    paths[0].menu = "File/";
    assert(!valid_menu(paths));
    paths[0].menu = "File//Recent";
    assert(!valid_menu(paths));

    checked := Menu_Item.[.{ menu = "View", title = "Grid", action = 1, checked = true, enabled = noop }];

    assert(valid_menu(checked));

    // The layout groups items by menu and keeps submenus where their first item appears.
    model := Menu_Item.[
        .{ menu = "File", title = "New", action = 1 },
        .{ menu = "Edit", title = "Copy", action = 2 },
        .{ menu = "File/Open Recent", title = "one", action = 3 },
        .{ menu = "File", separator = true },
        .{ menu = "File/Open Recent", title = "two", action = 4 },
        .{ menu = "File/Open Recent/Older", title = "three", action = 5 },
        .{ menu = "File", title = "Quit", action = 6 },
    ];

    assert(valid_menu(model));
    nodes := layout_menu(model);

    defer free_layout(nodes);

    // Node 0 is the menu bar; File, Edit, Open Recent and Older follow in order of appearance.
    assert(nodes.count == 5);
    assert(nodes[0].parent == -1 && nodes[0].entries.count == 2);
    assert(nodes[1].title == "File" && nodes[1].parent == 0);
    assert(nodes[2].title == "Edit" && nodes[2].parent == 0);
    assert(nodes[3].title == "Open Recent" && nodes[3].parent == 1);
    assert(nodes[4].title == "Older" && nodes[4].parent == 3);

    // File: New, the submenu, a separator, Quit.
    file := nodes[1].entries;

    assert(file.count == 4);
    assert(file[0].item == 0 && file[0].submenu == -1);
    assert(file[1].submenu == 3 && file[1].item == -1);
    assert(file[2].item == 3 && model[file[2].item].separator);
    assert(file[3].item == 6);

    recent := nodes[3].entries;

    assert(recent.count == 3 && recent[0].item == 2 && recent[1].item == 4 && recent[2].submenu == 4);
    assert(nodes[4].entries.count == 1 && nodes[4].entries[0].item == 5);

    // Check marks and the enabled state are kept per action, and a missing action changes nothing.
    menu: Native_Menu;

    defer free_states(*menu);
    track_items(*menu, checked);
    assert(is_menu_item_checked(*menu, 1));
    assert(item_enabled(*menu, 1));
    menu.states[0].checked = false;
    assert(!is_menu_item_checked(*menu, 1));
    assert(!is_menu_item_checked(*menu, 99));
    assert(!is_menu_item_checked(null, 1));
    assert(!set_menu_item_checked(null, 1, true));
}

//= exit 0
