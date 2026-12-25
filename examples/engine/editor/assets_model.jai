// The asset browser's model: what it lists, where it is, what is selected, and the edits it makes
// to files and assets. It needs no window, so tests drive it directly; `pane_assets.jai` draws it.
//
// The browser has two sources. The project's asset folder on disk (the root, found from the game's
// `assets.root`) is listed with `Extensions/File`; "Scene assets" is a virtual folder whose
// sub-folders are the game's pools, one for every registered asset type. Both are
// listed into one `Browser_Item` array, filtered and sorted into `view`.
//
// Dragging an item out of the browser carries a payload:
//   kind "asset/" and the asset type's name ("asset/mesh", "asset/material", ...):
//       `id` is the pool handle packed by `pack_handle` (generation in the high half), `data` is null;
//       `payload_handle` unpacks it.
//   kind "file": `data` points to the path string (relative to the browser's root) and lives as
//       long as the browser; `payload_path` reads it. `id` is the item's `File_Type`.

Fs :: #import "Extensions/File";
Sort :: #import "Sort";

// What a file is, by its name. Drives icons, filters and what opening it does.
File_Type :: enum u8 {
    FOLDER;
    SCENE;
    ASSET; // of a registered asset type, by its extension (or in a pool)
    SHADER;
    FONT;
    SCRIPT;
    TEXT;
    OTHER;
}

// Where an item comes from.
Item_Origin :: enum u8 {
    DISK; // a file or folder under the browser's root
    SCENE; // an asset in one of the game's pools
    GROUP; // a virtual folder of the pools ("Meshes")
}

// One line of the browser's listing. Its strings belong to the browser.
Browser_Item :: struct {
    origin: Item_Origin;
    type: File_Type;
    name: string;
    path: string; // DISK: relative to the root, with `/`
    key: string; // names the item across refreshes
    detail: string; // "1024 vertices", "48 kHz mono", ...
    size: s64; // bytes (DISK) or elements (SCENE)
    modified_ns: s64;
    asset: *Asset_Type; // of an ASSET item and of a GROUP, else null
    index: u32;
    generation: u32;
    linked: bool; // a DISK file whose asset is loaded in the game: `index` and `generation` are set
}

// The order of the listing. Folders always come first.
Sort_Mode :: enum u8 {
    NAME;
    TYPE;
    SIZE;
    MODIFIED;
}

// What will be done once the user confirms. There is one question at a time for the whole editor, so the ones about the
// open scene are here too.
Pending_Action :: enum u8 {
    NONE;
    DELETE; // the item named by `pending_key`
    LOAD_SCENE; // the scene file named by `pending_key`
    OPEN_SCENE; // the scene file at the path `pending_key`
    NEW_SCENE;
    CLOSE_EDITOR;
}

// What opening an item did.
Open_Result :: enum u8 {
    NOTHING;
    NAVIGATED; // a folder was entered
    CONFIRM; // a question is waiting: see `pending`
    IMPORTED; // a model, image or sound was loaded into the game's assets
    SHOWN; // a file the editor cannot open: its path was logged
    FAILED;
}

// The names the type filter offers: everything, scenes, every asset type, scripts and the rest. In
// temporary storage.
type_filter_names :: () -> [] string {
    names: [..] string;
    names.allocator = temp;
    array_add(*names, "All types");
    array_add(*names, "Scenes");
    for asset_types() array_add(*names, it.label);

    array_add(*names, "Scripts");
    array_add(*names, "Other");

    return names;
}

// The names the sort drop-down offers.
SORT_NAMES :: string.["Name", "Type", "Size", "Modified"];

// The browser's state: the location, the listing and what the pane shows of it.
Asset_Browser :: struct {
    root: string; // the asset folder on disk
    in_scene: bool; // looking at the game's pools instead of the disk
    folder: string; // DISK: the folder shown, relative to the root
    group: s32 = -1; // SCENE: the pool shown (an asset type's `index`), -1 for the list of pools

    items: [..] Browser_Item; // everything in the location
    view: [..] s32; // indices of `items` that pass the filter, in order
    search: Text_Edit;
    type_filter: s32; // an index of `type_filter_names`
    sort: Sort_Mode;
    descending: bool;
    tile_size: float = 88;
    list_mode: bool;

    selected: string; // the key of the selected item (owned)
    renaming: string; // the key of the item being renamed (owned)
    rename_edit: Text_Edit;
    expanded: [..] string; // folders of the tree that are open (owned)
    message: string; // the last thing that went wrong or was done (owned)

    pending: Pending_Action;
    pending_key: string; // owned

    paths: [..] *string; // paths handed to drag payloads, kept for the browser's life
    signature: u64; // what the last scan saw, to notice changes
    frames: s64;
    polls: s64; // scans of the disk and pools for changes
    refreshes: s64;
    thumb_serial: u64;
    initialised: bool;

    // The pane's signals and nodes.
    rev: int; // the listing, the view or the location changed: the pane builds its tiles again
    rev_signal: *Signal(int);
    sel_rev: int; // the selection changed: tiles repaint
    sel_signal: *Signal(int);
    layout_rev: int; // the tile size or the view mode changed
    layout_signal: *Signal(int);
    thumb_signal: *Signal(int);
    tree: [..] Tree_Node; // the folder tree as of `tree_rev`
    tree_rev: int = -1;
    confirm: Popup; // the open question, if any
    grid: *Node;
    split_node: *Node;
    compact: bool; // the pane is narrow: the toolbar takes two rows
    focus_node: *Node;
    columns: s32 = 1;
    split: *Signal(float);
}

// How many frames pass between looks at the disk and the pools.
BROWSER_POLL_FRAMES :: 60;

// The most entries one listing holds.
BROWSER_LIMIT :: 5000;

// --- File types ---

// The type of a file from its name. Folders are not told apart here.
file_type_of :: (name: string) -> File_Type {
    if ends_with_nocase(name, ".scene.json") return .SCENE;

    ext := to_lower_copy(Fs.extension(name),, temp);

    if ext == "scene" return .SCENE;
    if asset_type_for_file(name) return .ASSET;

    if ext == {
        case "wgsl"; return .SHADER;
        case "ttf"; #through;
        case "otf"; return .FONT;
        case "jai"; return .SCRIPT;
        case "json"; #through;
        case "txt"; #through;
        case "md"; #through;
        case "toml"; return .TEXT;
    }

    return .OTHER;
}

// The icon of a file type; an asset's comes from its type (`item_icon`).
file_type_icon :: (type: File_Type) -> Icon {
    if #complete type == {
        case .FOLDER; return .FOLDER;
        case .SCENE; return .SCENE;
        case .ASSET; return .FILE_BLANK;
        case .SHADER; return .SHADER;
        case .FONT; return .FONT;
        case .SCRIPT; return .JAI_FILE;
        case .TEXT; return .FILE;
        case .OTHER; return .FILE_BLANK;
    }
}

// The tint of a file type's icon (the library's tint for that icon).
file_type_color :: (type: File_Type) -> Color {
    return icon_tint(file_type_icon(type));
}

// The icon of an item.
item_icon :: (item: *Browser_Item) -> Icon {
    if item.type != .ASSET return file_type_icon(item.type);

    icon, _ := asset_icon(item.asset);

    return icon;
}

// The tint of an item's icon.
item_color :: (item: *Browser_Item) -> Color {
    return icon_tint(item_icon(item));
}

// The long name of an item's type, for the list view and tooltips.
item_type_name :: (item: *Browser_Item) -> string {
    if item.type == .ASSET {
        words := replace(item.asset.name, "_", " ",, temp);
        if words.count && words[0] >= #char "a" && words[0] <= #char "z" {
            words = copy_string(words,, temp);
            words[0] -= 32;
        }

        return words;
    }

    if #complete item.type == {
        case .FOLDER; return "Folder";
        case .SCENE; return "Scene";
        case .SHADER; return "Shader";
        case .FONT; return "Font";
        case .SCRIPT; return "Script";
        case .TEXT; return "Text";
        case .ASSET; #through;
        case .OTHER; return "File";
    }
}

// The short label of the badge in a tile's corner: the extension of a file, the type of an asset.
item_badge :: (item: Browser_Item) -> string {
    if item.type == .FOLDER return "";
    if item.origin == .SCENE return item.asset.badge;

    return to_upper_copy(Fs.extension(item.name),, temp);
}

// A handle's index and generation in one number.
pack_handle :: (index: u32, generation: u32) -> s64 {
    return cast(s64) (((cast(u64) generation) << 32) | cast(u64) index);
}

// The index and generation `pack_handle` made.
payload_handle :: (id: s64) -> index: u32, generation: u32 {
    bits := cast(u64) id;
    return cast(u32) (bits & 0xFFFFFFFF), cast(u32) (bits >> 32);
}

// The asset type a payload of kind "asset/..." carries, or null.
payload_asset_type :: (payload: *Drag_Payload) -> *Asset_Type {
    for asset_types() {
        if payload.kind == asset_payload_kind(it) return it;
    }

    return null;
}

// The path a payload of kind "file" carries.
payload_path :: (payload: *Drag_Payload) -> string {
    if payload.kind != "file" || !payload.data return "";
    return (cast(*string) payload.data).*;
}

// --- The state ---

// Makes the state ready and lists the first folder. Called by every entry point, so the browser
// works as soon as the editor exists.
browser_init :: (ed: *Editor) {
    b := *ed.browser;
    if b.initialised return;

    b.initialised = true;
    browser_set_root(ed, browser_default_root(ed.game));
}

// The asset folder to start in: the game's `assets.root` when it is a folder, else the first of a
// few places the editor is usually started from.
browser_default_root :: (game: *Game) -> string {
    candidates: [4] string = .[game.assets.root, "../assets", "assets", "examples/engine/assets"];

    for candidates {
        if it.count && it != "." && Fs.is_directory(it) return it;
    }

    return ".";
}

// Points the browser at an asset folder and lists it.
browser_set_root :: (ed: *Editor, path: string) {
    b := *ed.browser;
    b.initialised = true;

    set_string(*b.root, path);
    set_string(*b.folder, "");
    set_string(*b.selected, "");
    set_string(*b.renaming, "");
    b.in_scene = false;
    b.group = -1;

    for b.expanded Basic.free(it.data);

    b.expanded.count = 0;
    array_add(*b.expanded, copy_string(""));
    array_add(*b.expanded, copy_string("scene:"));

    browser_refresh(ed);
}

// Replaces a string the browser owns.
set_string :: (target: *string, text: string) {
    fresh := copy_string(text);
    if target.data Basic.free(target.data);
    target.* = fresh;
}

// Releases everything the browser holds (the editor calls this when it closes).
free_browser :: (ed: *Editor) {
    free_console(ed);
    b := *ed.browser;

    free_listing(b);
    free_tree(b);
    array_free(b.items);
    array_free(b.view);
    free(*b.search);
    free(*b.rename_edit);

    for b.expanded Basic.free(it.data);

    array_free(b.expanded);

    for b.paths {
        Basic.free(it.data);
        Basic.free(it);
    }

    array_free(b.paths);

    Basic.free(b.root.data);
    Basic.free(b.folder.data);
    Basic.free(b.selected.data);
    Basic.free(b.renaming.data);
    Basic.free(b.message.data);
    Basic.free(b.pending_key.data);

    b.* = .{};
}

// Tells the pane the listing or the location changed.
browser_changed :: (ed: *Editor) {
    b := *ed.browser;
    b.rev += 1;
    if b.rev_signal set(b.rev_signal, b.rev);
}

// Tells the pane the selection changed, which repaints without building again.
browser_repaint :: (ed: *Editor) {
    b := *ed.browser;
    b.sel_rev += 1;
    if b.sel_signal set(b.sel_signal, b.sel_rev);
}

// Tells the pane the tile size or the view mode changed.
browser_layout_changed :: (ed: *Editor) {
    b := *ed.browser;
    b.layout_rev += 1;
    if b.layout_signal set(b.layout_signal, b.layout_rev);
}

// Notes what happened, for the status line.
browser_say :: (ed: *Editor, format: string, args: ..Any) {
    set_string(*ed.browser.message, tprint(format, ..args));
    browser_changed(ed);
}

// --- Listing ---

// Releases the strings of the listing and empties it.
free_listing :: (b: *Asset_Browser) {
    for b.items {
        Basic.free(it.name.data);
        Basic.free(it.path.data);
        Basic.free(it.key.data);
        Basic.free(it.detail.data);
    }

    b.items.count = 0;
    b.view.count = 0;
}

// Reads the location again and rebuilds the filtered view.
browser_refresh :: (ed: *Editor) {
    browser_init(ed);
    b := *ed.browser;
    b.refreshes += 1;

    free_listing(b);
    if b.in_scene list_scene(ed);
    else list_disk(ed);

    browser_rebuild_view(ed);
    b.signature = browser_signature(ed);
    browser_changed(ed);
}

// Whether a name passes the search text (case does not matter).
matches_search :: (b: *Asset_Browser, name: string) -> bool {
    text := contents(*b.search);
    if !text.count return true;

    return contains(to_lower_copy(name,, temp), to_lower_copy(text,, temp));
}

// Whether the type filter (an index of `type_filter_names`) lets an item through.
passes_type :: (filter: s32, item: Browser_Item) -> bool {
    if filter <= 0 return true;
    if filter == 1 return item.type == .SCENE;

    types := asset_types();
    at := filter - 2;

    if at < types.count return item.asset == types[at];
    if at == types.count return item.type == .SCRIPT;

    return item.type == .SHADER || item.type == .FONT || item.type == .TEXT || item.type == .OTHER;
}

// Adds an item to the listing, copying its strings.
add_item :: (b: *Asset_Browser, item: Browser_Item) {
    copy := item;
    copy.name = copy_string(item.name);
    copy.path = copy_string(item.path);
    copy.key = copy_string(item.key);
    copy.detail = copy_string(item.detail);

    array_add(*b.items, copy);
}

// Lists the folder on disk. A search lists everything below it.
list_disk :: (ed: *Editor) {
    b := *ed.browser;
    base := ifx b.folder.count then Fs.join(b.root, b.folder) else b.root;
    searching := contents(*b.search).count > 0;

    options := Fs.Walk_Options.{ recursive = searching, include_directories = true, skip_hidden_files = true, skip_hidden_directories = true, limit = BROWSER_LIMIT };
    entries, failure, truncated := Fs.list(base, options);

    defer Fs.free_entries(entries);

    if Fs.failed(failure) {
        set_string(*b.message, tprint("cannot list '%': %", base, Fs.describe(failure)));
        return;
    }

    for entry: entries {
        path := ifx b.folder.count then Fs.join(b.folder, entry.path) else entry.path;
        full := Fs.join(b.root, path);
        info, stat_failure := Fs.stat(full);

        if Fs.failed(stat_failure) continue;

        item: Browser_Item;
        item.origin = .DISK;
        item.name = entry.name;
        item.path = path;
        item.key = tprint("d:%", path);
        item.size = info.size;
        item.modified_ns = info.modified_ns;
        item.type = ifx entry.kind == .DIRECTORY then File_Type.FOLDER else file_type_of(entry.name);

        if item.type == .ASSET {
            item.asset = asset_type_for_file(entry.name);
            link_disk_asset(ed.game, *item);
        }

        add_item(b, item);
    }

    if truncated set_string(*b.message, tprint("showing only the first % entries", BROWSER_LIMIT));
}

// Finds the asset loaded from a disk file, if any, and links the item to it.
link_disk_asset :: (game: *Game, item: *Browser_Item) {
    pool := item.asset.pool(*game.assets, item.asset);

    for source, index: pool.sources {
        if !pool.alive[index] || !source.path.count || !ends_with(source.path, item.path) continue;

        item.linked = true;
        item.index = cast(u32) index;
        item.generation = pool.generations[index];

        return;
    }
}

// Lists the pools: either the pools themselves or the assets of one.
list_scene :: (ed: *Editor) {
    b := *ed.browser;
    game := ed.game;

    if b.group < 0 {
        for type: asset_types() {
            item: Browser_Item;
            item.origin = .GROUP;
            item.type = .FOLDER;
            item.name = type.label;
            item.key = tprint("g:%", type.index);
            item.asset = type;
            item.size = type.pool(*game.assets, type).live;
            item.detail = tprint("% assets", item.size);
            add_item(b, item);
        }

        return;
    }

    add_pool_items(b, game, asset_types()[b.group]);
}

add_pool_items :: (b: *Asset_Browser, game: *Game, type: *Asset_Type) {
    for entry: asset_entries(game, type) {
        item: Browser_Item;
        item.origin = .SCENE;
        item.type = .ASSET;
        item.name = entry.name;
        item.detail = entry.detail;
        item.key = tprint("s:%:%:%", type.index, entry.index, entry.generation);
        item.asset = type;
        item.index = entry.index;
        item.generation = entry.generation;
        item.size = entry.size;
        add_item(b, item);
    }
}

// Rebuilds `view`: the items that pass the search and the type filter, in the chosen order.
browser_rebuild_view :: (ed: *Editor) {
    b := *ed.browser;
    b.view.count = 0;
    searching := contents(*b.search).count > 0;

    for item, index: b.items {
        if searching && !matches_search(b, item.name) continue;

        if item.type == .FOLDER {
            if b.type_filter > 0 && searching continue;
        } else if !passes_type(b.type_filter, item) {
            continue;
        }

        array_add(*b.view, cast(s32) index);
    }

    Sort.quick_sort(b.view, b, (x: s32, y: s32, b: *Asset_Browser) -> s64 {
        return compare_items(b, b.items[x], b.items[y]);
    });
}

// The order of two items: folders first, then by the sort mode, then by name.
compare_items :: (b: *Asset_Browser, x: Browser_Item, y: Browser_Item) -> s64 {
    if (x.type == .FOLDER) != (y.type == .FOLDER) return ifx x.type == .FOLDER then -1 else 1;

    result: s64;

    if b.sort == {
        case .NAME; // only the name decides, below
        case .TYPE; result = cast(s64) x.type - cast(s64) y.type;
        case .SIZE; result = ifx x.size < y.size then -1 else ifx x.size > y.size then 1 else 0;
        case .MODIFIED; result = ifx x.modified_ns < y.modified_ns then -1 else ifx x.modified_ns > y.modified_ns then 1 else 0;
    }

    if b.descending && b.sort != .NAME result = -result;
    if result != 0 return result;

    name := compare_strings(to_lower_copy(x.name,, temp), to_lower_copy(y.name,, temp));
    if b.descending && b.sort == .NAME name = -name;

    return name;
}

// -1, 0 or 1 for two strings in byte order.
compare_strings :: (a: string, b: string) -> s64 {
    n := min(a.count, b.count);

    for 0..n - 1 {
        if a[it] != b[it] return ifx a[it] < b[it] then -1 else 1;
    }

    return ifx a.count < b.count then -1 else ifx a.count > b.count then 1 else 0;
}

// The item at a place of the shown list, or null.
browser_item :: (ed: *Editor, position: s64) -> *Browser_Item {
    b := *ed.browser;
    if position < 0 || position >= b.view.count return null;
    return *b.items[b.view[position]];
}

// A number that changes when the disk folder or the pools do. `browser_tick` compares it to the
// last one to notice changes made outside the browser.
browser_signature :: (ed: *Editor) -> u64 {
    b := *ed.browser;
    hash: u64 = 1469598103934665603;

    mix :: (hash: *u64, value: u64) {
        hash.* = (hash.* ^ value) * 1099511628211;
    }

    if b.in_scene {
        for type: asset_types() {
            pool := type.pool(*ed.game.assets, type);
            mix(*hash, cast(u64) pool.live);

            if b.group >= 0 && b.group != type.index continue;

            for pool.generations mix(*hash, cast(u64) it + cast(u64) pool.versions[it_index] * 31 + cast(u64) pool.names[it_index].count);
        }

        return hash;
    }

    base := ifx b.folder.count then Fs.join(b.root, b.folder) else b.root;
    info, failure := Fs.stat(base);

    if Fs.failed(failure) return hash;

    mix(*hash, cast(u64) info.modified_ns);

    searching := contents(*b.search).count > 0;
    entries := Fs.list(base, .{ recursive = searching, include_directories = true, limit = BROWSER_LIMIT });

    defer Fs.free_entries(entries);

    for entries {
        file, file_failure := Fs.stat(Fs.join(base, it.path));
        if Fs.failed(file_failure) continue;

        mix(*hash, cast(u64) file.modified_ns);
        mix(*hash, cast(u64) file.size);
        mix(*hash, cast(u64) it.name.count);
    }

    mix(*hash, cast(u64) entries.count);

    return hash;
}

// Called every frame. Every `BROWSER_POLL_FRAMES` frames it looks at the disk and the pools and
// lists again when something changed; it also tells the pane when a picture finished drawing.
browser_tick :: (ed: *Editor) {
    b := *ed.browser;

    confirm_sync(ed); // a question about the scene comes up whether or not the browser was ever shown
    if !b.initialised return;

    b.frames += 1;

    if b.frames % BROWSER_POLL_FRAMES == 0 {
        b.polls += 1;

        if browser_signature(ed) != b.signature {
            browser_refresh(ed);
            browser_prune_selection(ed);
        }
    }

    grid_sync(ed);

    if b.thumb_serial != ed.thumbnails.serial {
        b.thumb_serial = ed.thumbnails.serial;
        if b.thumb_signal set(b.thumb_signal, cast(int) b.thumb_serial);
    }
}

// Whether the browser's grid has the keyboard.
browser_has_focus :: (ed: *Editor) -> bool {
    b := *ed.browser;
    return b.focus_node != null && ed.ui != null && ed.ui.focus == b.focus_node;
}

// --- Location ---

// Shows a folder of the disk.
browser_navigate :: (ed: *Editor, folder: string) {
    browser_init(ed);
    b := *ed.browser;

    b.in_scene = false;
    b.group = -1;
    set_string(*b.folder, folder);
    set_string(*b.selected, "");
    set_string(*b.renaming, "");
    browser_expand_parents(ed, folder);
    browser_refresh(ed);
}

// Shows the scene assets: the pools (`group` -1) or one of them.
browser_navigate_scene :: (ed: *Editor, group: s32) {
    browser_init(ed);
    b := *ed.browser;

    b.in_scene = true;
    b.group = group;
    set_string(*b.selected, "");
    set_string(*b.renaming, "");
    browser_refresh(ed);
}

// Goes up one folder (from a pool to the list of pools).
browser_up :: (ed: *Editor) {
    b := *ed.browser;

    if b.in_scene {
        if b.group >= 0 browser_navigate_scene(ed, -1);
        return;
    }

    if b.folder.count browser_navigate(ed, copy_string(Fs.parent(b.folder),, temp));
}

// One part of the path above the listing.
Crumb :: struct {
    label: string;
    folder: string; // DISK: where it goes
    scene: bool;
    group: s32 = -1;
}

// The path to the current location as clickable parts. In temporary storage.
browser_crumbs :: (ed: *Editor) -> [..] Crumb {
    b := *ed.browser;
    crumbs: [..] Crumb;
    crumbs.allocator = temp;

    if b.in_scene {
        array_add(*crumbs, .{ label = "Scene assets", scene = true, group = -1 });
        if b.group >= 0 array_add(*crumbs, .{ label = asset_types()[b.group].label, scene = true, group = b.group });
        return crumbs;
    }

    array_add(*crumbs, .{ label = "Assets", folder = "" });
    if !b.folder.count return crumbs;

    built := "";

    for part: Fs.components(b.folder) {
        built = ifx built.count then tprint("%/%", built, part) else copy_string(part,, temp);
        array_add(*crumbs, .{ label = part, folder = built });
    }

    return crumbs;
}

// Opens the folders above a path in the tree.
browser_expand_parents :: (ed: *Editor, folder: string) {
    b := *ed.browser;
    built := "";

    set_expanded_path(b, "", true);

    for part: Fs.components(folder) {
        built = ifx built.count then tprint("%/%", built, part) else copy_string(part,, temp);
        if built != folder set_expanded_path(b, built, true);
    }
}

// Whether a tree node is open: a folder's path, "" for the root, "scene:" for the scene assets.
is_path_expanded :: (b: *Asset_Browser, path: string) -> bool {
    for b.expanded if it == path return true;
    return false;
}

// Opens or closes a tree node.
set_expanded_path :: (b: *Asset_Browser, path: string, open: bool) {
    for b.expanded {
        if it == path {
            if !open {
                Basic.free(it.data);
                array_unordered_remove_by_index(*b.expanded, it_index);
            }

            return;
        }
    }

    if open array_add(*b.expanded, copy_string(path));
}

// One line of the folder tree.
Tree_Node :: struct {
    label: string;
    path: string; // DISK: the folder
    depth: s32;
    icon: Icon;
    color: Color;
    has_children: bool;
    expanded: bool;
    scene: bool;
    group: s32 = -1;
    current: bool; // the browser is showing this one
    key: string; // for `is_path_expanded`
}

// The tree: the asset folder and its open folders, then the scene assets with a node per pool.
// In temporary storage.
browser_tree :: (ed: *Editor) -> [..] Tree_Node {
    browser_init(ed);
    b := *ed.browser;
    rows: [..] Tree_Node;
    rows.allocator = temp;

    root_open := is_path_expanded(b, "");
    folders := sub_folders(b, "");

    array_add(*rows, .{ label = "Assets", path = "", icon = ifx root_open then Icon.FOLDER_OPEN else Icon.FOLDER, color = file_type_color(.FOLDER),
                         has_children = folders.count > 0, expanded = root_open, current = !b.in_scene && !b.folder.count, key = "" });
    if root_open add_tree_folders(b, "", 1, *rows);

    scene_open := is_path_expanded(b, "scene:");

    array_add(*rows, .{ label = "Scene assets", icon = .CUBE, color = to_linear(hex(0x8FD3FFFF)), has_children = true, expanded = scene_open, scene = true, group = -1,
                         current = b.in_scene && b.group < 0, key = "scene:" });

    if scene_open {
        for type: asset_types() {
            icon, _ := asset_icon(type);

            array_add(*rows, .{ label = type.label, depth = 1, icon = icon, color = icon_tint(icon),
                                 scene = true, group = cast(s32) type.index, current = b.in_scene && b.group == type.index });
        }
    }

    return rows;
}

// Releases the cached tree.
free_tree :: (b: *Asset_Browser) {
    for b.tree {
        Basic.free(it.label.data);
        Basic.free(it.path.data);
        Basic.free(it.key.data);
    }

    array_free(b.tree);
}

// The tree as of the last change of the listing; it is only read from the disk again then.
browser_tree_cached :: (ed: *Editor) -> [] Tree_Node {
    b := *ed.browser;

    browser_init(ed);

    if b.tree_rev != b.rev {
        rows := browser_tree(ed);

        for b.tree {
            Basic.free(it.label.data);
            Basic.free(it.path.data);
            Basic.free(it.key.data);
        }

        b.tree.count = 0;

        for rows {
            copy := it;
            copy.label = copy_string(it.label);
            copy.path = copy_string(it.path);
            copy.key = copy_string(it.key);
            array_add(*b.tree, copy);
        }

        b.tree_rev = b.rev;
    }

    return b.tree;
}

add_tree_folders :: (b: *Asset_Browser, parent: string, depth: s32, rows: *[..] Tree_Node) {
    for name: sub_folders(b, parent) {
        path := ifx parent.count then tprint("%/%", parent, name) else name;
        open := is_path_expanded(b, path);
        children := sub_folders(b, path);

        array_add(rows, .{ label = name, path = path, depth = depth, icon = ifx open then Icon.FOLDER_OPEN else Icon.FOLDER, color = file_type_color(.FOLDER),
                           has_children = children.count > 0, expanded = open, current = !b.in_scene && b.folder == path, key = path });
        if open add_tree_folders(b, path, depth + 1, rows);
    }
}

// The names of the folders directly in a folder of the disk. In temporary storage.
sub_folders :: (b: *Asset_Browser, parent: string) -> [..] string {
    names: [..] string;
    names.allocator = temp;

    base := ifx parent.count then Fs.join(b.root, parent) else b.root;
    entries := Fs.list(base, .{ include_files = false, include_directories = true, skip_hidden_directories = true });

    defer Fs.free_entries(entries);

    for entries array_add(*names, copy_string(it.name,, temp));

    return names;
}

// --- Selection ---

// The index in `items` of the item with a key, or -1.
find_item :: (b: *Asset_Browser, key: string) -> s64 {
    for b.items if it.key == key return it_index;
    return -1;
}

// The selected item, or null.
browser_selected :: (ed: *Editor) -> *Browser_Item {
    b := *ed.browser;
    if !b.selected.count return null;

    index := find_item(b, b.selected);
    if index < 0 return null;

    return *b.items[index];
}

// Selects an item by its key ("" selects nothing).
browser_select_key :: (ed: *Editor, key: string) {
    b := *ed.browser;
    if b.selected == key return;

    renaming := b.renaming.count > 0 && b.renaming != key;

    set_string(*b.selected, key);
    if renaming set_string(*b.renaming, "");

    if renaming browser_changed(ed);

    browser_repaint(ed);
}

// Selects the item at a place of the shown list (-1 selects nothing).
browser_select :: (ed: *Editor, position: s64) {
    item := browser_item(ed, position);
    browser_select_key(ed, ifx item then copy_string(item.key,, temp) else "");
}

// The place of the selection in the shown list, or -1.
browser_selected_position :: (ed: *Editor) -> s64 {
    b := *ed.browser;

    for b.view {
        if b.items[it].key == b.selected return it_index;
    }

    return -1;
}

// Moves the selection through the shown list by `delta` places, staying inside it. With nothing
// selected the first or the last item is picked.
browser_move_selection :: (ed: *Editor, delta: s64) {
    b := *ed.browser;
    if !b.view.count return;

    position := browser_selected_position(ed);

    if position < 0 position = ifx delta > 0 then -1 else b.view.count;

    browser_select(ed, clamp(position + delta, 0, b.view.count - 1));
}

// Drops the selection when its item is gone.
browser_prune_selection :: (ed: *Editor) {
    b := *ed.browser;
    if b.selected.count && find_item(b, b.selected) < 0 browser_select_key(ed, "");
}

// Sets the search text and lists again (a search looks in every folder below).
browser_set_search :: (ed: *Editor, text: string) {
    set_contents(*ed.browser.search, text);
    browser_refresh(ed);
}

// Chooses what the type filter lets through (an index of `type_filter_names`).
browser_set_type_filter :: (ed: *Editor, filter: s32) {
    ed.browser.type_filter = filter;
    browser_rebuild_view(ed);
    browser_changed(ed);
}

// Chooses the order of the listing; choosing the same mode again flips it.
browser_set_sort :: (ed: *Editor, mode: Sort_Mode, flip := true) {
    b := *ed.browser;

    if flip && b.sort == mode b.descending = !b.descending;
    else b.descending = false;

    b.sort = mode;
    browser_rebuild_view(ed);
    browser_changed(ed);
}

// --- Pictures ---

// How a tile is drawn.
Tile_Visual :: enum u8 {
    ICON; // the type's icon
    PICTURE; // the asset's rendered picture
    SWATCH; // a material's base colour, while its picture is pending
    WAVEFORM; // an audio clip's samples
}

// What a tile of an item shows now. Starts the picture drawing as a side effect.
tile_visual :: (ed: *Editor, item: *Browser_Item) -> Tile_Visual {
    if item.type != .ASSET return .ICON;
    if item.origin == .DISK && !item.linked return .ICON;
    if item.asset.waveform return .WAVEFORM;

    picture := thumbnail_for(ed, item.asset, item.index, item.generation);
    if picture && picture.ready return .PICTURE;

    return ifx item.asset.color then Tile_Visual.SWATCH else .ICON;
}

// The colour of an asset that has one (grey for a stale handle).
item_swatch :: (game: *Game, item: *Browser_Item) -> Color {
    pool := item.asset.pool(*game.assets, item.asset);
    if !item.asset.color || !slot_alive(pool, item.index, item.generation) return .{ 0.5, 0.5, 0.5, 1 };

    return item.asset.color(pool, item.asset, item.index);
}

// --- Drag and drop ---

// What dragging an item carries (see the top of this file). The label is the item's name.
browser_payload :: (ed: *Editor, item: *Browser_Item) -> Drag_Payload {
    b := *ed.browser;

    if item.origin == .SCENE || item.linked {
        return .{ kind = asset_payload_kind(item.asset), id = pack_handle(item.index, item.generation), label = item.name };
    }

    path: *string;
    for b.paths if it.* == item.path path = it;

    if !path {
        path = New(string);
        path.* = copy_string(item.path);
        array_add(*b.paths, path);
    }

    return .{ kind = "file", id = cast(s64) item.type, data = path, label = item.name };
}

// --- Editing ---

// A name for a new item in a folder that nothing there has yet: "New Folder", "New Folder-1", ...
unique_path :: (folder: string, stem: string, extension: string) -> string {
    candidate := ifx extension.count then tprint("%.%", stem, extension) else copy_string(stem,, temp);
    number := 0;

    while Fs.exists(Fs.join(folder, candidate)) {
        number += 1;
        candidate = ifx extension.count then tprint("%-%.%", stem, number, extension) else tprint("%-%", stem, number);
    }

    return candidate;
}

// The folder new files go in: the one shown, or the root while looking at the pools.
browser_target_folder :: (ed: *Editor) -> string {
    b := *ed.browser;
    return ifx b.in_scene || !b.folder.count then b.root else Fs.join(b.root, b.folder);
}

// The key of a file of the shown folder.
disk_key :: (b: *Asset_Browser, name: string) -> string {
    return ifx b.folder.count then tprint("d:%/%", b.folder, name) else tprint("d:%", name);
}

// Writes a new file in the current folder and selects it. Returns its name, or "" when it could
// not be written. Looking at the pools, the file goes in the root.
create_file :: (ed: *Editor, stem: string, extension: string, text: string) -> string {
    browser_init(ed);
    b := *ed.browser;
    if b.in_scene browser_navigate(ed, "");

    folder := browser_target_folder(ed);
    name := unique_path(folder, stem, extension);
    failure := Fs.write_text(Fs.join(folder, name), text);

    if Fs.failed(failure) {
        browser_say(ed, "cannot create '%': %", name, Fs.describe(failure));
        return "";
    }

    browser_refresh(ed);
    browser_select_key(ed, disk_key(b, name));

    return name;
}

// Makes a folder in the current folder. Returns its name, or "" when it failed.
browser_create_folder :: (ed: *Editor, stem := "New Folder") -> string {
    browser_init(ed);
    b := *ed.browser;
    if b.in_scene browser_navigate(ed, "");

    folder := browser_target_folder(ed);
    name := unique_path(folder, stem, "");
    failure := Fs.make_dir(Fs.join(folder, name));

    if Fs.failed(failure) {
        browser_say(ed, "cannot create '%': %", name, Fs.describe(failure));
        return "";
    }

    browser_refresh(ed);
    browser_select_key(ed, disk_key(b, name));

    return name;
}

// The text of a new material file.
MATERIAL_TEMPLATE :: "{ \"format\": \"jacket-material\", \"base_color\": \"#e7e7e7ff\", \"metallic\": 0, \"roughness\": 0.5, \"emissive\": \"#000000ff\" }\n";

// Makes a material file in the current folder. Returns its name, or "" when it failed.
browser_create_material :: (ed: *Editor, stem := "New Material") -> string {
    return create_file(ed, stem, "material", MATERIAL_TEMPLATE);
}

// Makes an empty scene file in the current folder. Returns its name, or "" when it failed.
browser_create_scene :: (ed: *Editor, stem := "New Scene") -> string {
    return create_file(ed, stem, "scene", "{ \"format\": \"jacket-scene\", \"version\": 1, \"entities\": [] }\n");
}

// The source of a new script named after `name`: the same template as Entity ▸ Add Script, so it
// builds into a script component. In temporary storage.
script_template :: (name: string) -> string {
    return script_source(script_type_name(name),, temp);
}

// A script's name as a type: no spaces, starting with a capital. In temporary storage.
script_type_name :: (name: string) -> string {
    out: [..] u8;
    out.allocator = temp;
    upper := true;

    for name {
        c := it;
        lower_letter := c >= #char "a" && c <= #char "z";
        letter := lower_letter || (c >= #char "A" && c <= #char "Z");
        digit := c >= #char "0" && c <= #char "9";

        if !letter && !digit && c != #char "_" {
            upper = true;
            continue;
        }

        if !out.count && digit array_add(*out, #char "_");

        array_add(*out, ifx upper && lower_letter then cast(u8) (c - 32) else c);
        upper = false;
    }

    if !out.count return "Script";

    return string.{ out.count, out.data };
}

// Makes a Jai script in the current folder from the behaviour template. Returns its name, or ""
// when it failed.
browser_create_script :: (ed: *Editor, stem := "NewBehaviour") -> string {
    return create_file(ed, stem, "jai", script_template(stem));
}

// Whether a name can be given to a file: not empty, no folders in it, not "." or "..".
valid_file_name :: (name: string) -> bool {
    if !name.count || name == "." || name == ".." return false;

    for name {
        if it == #char "/" || it == #char "\\" return false;
    }

    return true;
}

// Starts renaming an item (the pane shows a field where its name is).
browser_begin_rename :: (ed: *Editor, key: string) {
    b := *ed.browser;
    index := find_item(b, key);

    if index < 0 || b.items[index].origin == .GROUP return;

    name := copy_string(b.items[index].name,, temp);

    browser_select_key(ed, key);
    set_string(*b.renaming, key);
    set_contents(*b.rename_edit, name);
    browser_changed(ed);
}

// Moves a file or folder of the disk into another folder (both relative to the root). Returns
// false when it cannot move there: into itself, or onto a name that is taken.
browser_move_into :: (ed: *Editor, from: string, folder: string) -> bool {
    b := *ed.browser;

    if !from.count return false;

    source := copy_string(Fs.join(b.root, from),, temp);
    target_folder := copy_string(ifx folder.count then Fs.join(b.root, folder) else b.root,, temp);

    if Fs.is_within(target_folder, source) return false;

    target := copy_string(Fs.join(target_folder, Fs.file_name(from)),, temp);
    if target == source return false;

    failure := Fs.move(source, target);

    if Fs.failed(failure) {
        browser_say(ed, "cannot move '%': %", Fs.file_name(from), Fs.describe(failure));
        return false;
    }

    browser_refresh(ed);
    browser_prune_selection(ed);

    return true;
}

// Stops renaming without changing anything.
browser_cancel_rename :: (ed: *Editor) {
    b := *ed.browser;
    if !b.renaming.count return;

    set_string(*b.renaming, "");
    browser_changed(ed);
}

// Renames an item: a file or folder on disk is moved to the new name; an asset keeps its pool
// slot and gets the new name. Returns false when the name is taken or not allowed.
browser_rename :: (ed: *Editor, key: string, new_name: string) -> bool {
    b := *ed.browser;
    index := find_item(b, key);

    if index < 0 return false;

    item := b.items[index];
    if item.origin == .GROUP || !new_name.count || new_name == item.name return false;

    if item.origin == .SCENE {
        rename_asset(ed.game, item, new_name);
        browser_refresh(ed);
        return true;
    }

    if !valid_file_name(new_name) {
        browser_say(ed, "'%' is not a file name", new_name);
        return false;
    }

    from := copy_string(Fs.join(b.root, item.path),, temp);
    to := copy_string(Fs.join(Fs.parent(from), new_name),, temp);
    failure := Fs.move(from, to);

    if Fs.failed(failure) {
        browser_say(ed, "cannot rename '%': %", item.name, Fs.describe(failure));
        return false;
    }

    parent := copy_string(Fs.parent(item.path),, temp);
    new_path := ifx parent.count then tprint("%/%", parent, new_name) else copy_string(new_name,, temp);

    browser_refresh(ed);
    browser_select_key(ed, tprint("d:%", new_path));

    return true;
}

// Gives a pooled asset a new name.
rename_asset :: (game: *Game, item: Browser_Item, new_name: string) {
    item.asset.pool(*game.assets, item.asset).names[item.index] = intern(new_name);
}

// Commits the rename in progress with the text of the field.
browser_commit_rename :: (ed: *Editor) -> bool {
    b := *ed.browser;
    if !b.renaming.count return false;

    key := copy_string(b.renaming,, temp);

    set_string(*b.renaming, "");
    ok := browser_rename(ed, key, contents(*b.rename_edit));

    browser_changed(ed);

    return ok;
}

// Copies a file or folder next to itself ("name-1.ext"), or an asset whose type can be copied.
// Returns false for items that cannot be copied.
browser_duplicate :: (ed: *Editor, key: string) -> bool {
    b := *ed.browser;
    index := find_item(b, key);

    if index < 0 return false;

    item := b.items[index];

    if item.origin == .SCENE {
        pool := item.asset.pool(*ed.game.assets, item.asset);
        if !item.asset.copy || !slot_alive(pool, item.index, item.generation) return false;

        copied, generation := item.asset.copy(pool, item.asset, item.index, tprint("% copy", item.name));

        browser_refresh(ed);
        browser_select_key(ed, tprint("s:%:%:%", item.asset.index, copied, generation));

        return true;
    }

    if item.origin != .DISK return false;

    from := copy_string(Fs.join(b.root, item.path),, temp);
    parent := copy_string(Fs.parent(from),, temp);
    stem := ifx item.type == .FOLDER then item.name else Fs.stem(item.name);
    extension := ifx item.type == .FOLDER then "" else Fs.extension(item.name);
    name := unique_path(parent, stem, extension);
    to := Fs.join(parent, name);

    failure := ifx item.type == .FOLDER then Fs.copy_tree(from, to) else Fs.copy(from, to);

    if Fs.failed(failure) {
        browser_say(ed, "cannot duplicate '%': %", item.name, Fs.describe(failure));
        return false;
    }

    path_parent := copy_string(Fs.parent(item.path),, temp);

    browser_refresh(ed);
    browser_select_key(ed, tprint("d:%", ifx path_parent.count then tprint("%/%", path_parent, name) else name));

    return true;
}

// Deletes a file or folder from the disk, or removes an asset from its pool. Returns false when
// it could not be deleted. The pane asks first (`browser_ask_delete`).
browser_delete :: (ed: *Editor, key: string) -> bool {
    b := *ed.browser;
    index := find_item(b, key);

    if index < 0 return false;

    item := b.items[index];

    if item.origin == .GROUP return false;

    if item.origin == .SCENE {
        remove_pooled(ed.game, item);
        browser_refresh(ed);
        browser_prune_selection(ed);
        return true;
    }

    full := Fs.join(b.root, item.path);
    failure := ifx item.type == .FOLDER then Fs.remove_tree(full) else Fs.erase(full);

    if Fs.failed(failure) {
        browser_say(ed, "cannot delete '%': %", item.name, Fs.describe(failure));
        return false;
    }

    browser_refresh(ed);
    browser_prune_selection(ed);

    return true;
}

// Removes an asset from its pool.
remove_pooled :: (game: *Game, item: Browser_Item) {
    item.asset.remove_slot(item.asset.pool(*game.assets, item.asset), item.index, item.generation);
}

// Asks to delete an item: the pane shows a question, and `browser_confirm` does it.
browser_ask_delete :: (ed: *Editor, key: string) {
    browser_ask(ed, .DELETE, key);
}

// Asks the user before `action` is done, in place of a question that is still open.
browser_ask :: (ed: *Editor, action: Pending_Action, key := "") {
    b := *ed.browser;

    // The popup shows the question it was built for, so it goes; the next frame opens one for the new question.
    close_popup(b.confirm);

    b.pending = action;
    set_string(*b.pending_key, key);
    browser_changed(ed);
}

// Does what the pending question asked.
browser_confirm :: (ed: *Editor) -> bool {
    b := *ed.browser;
    action := b.pending;
    key := copy_string(b.pending_key,, temp);

    b.pending = .NONE;
    set_string(*b.pending_key, "");
    browser_changed(ed);

    if #complete action == {
        case .DELETE; return browser_delete(ed, key);
        case .LOAD_SCENE; return browser_load_scene(ed, key);
        case .OPEN_SCENE; return editor_open_scene(ed, key);
        case .NEW_SCENE;
            editor_new_scene(ed);
            return true;
        case .CLOSE_EDITOR;
            if ed.ui close(ed.ui, MAIN_WINDOW);

            return true;
        case .NONE; return false;
    }
}

// Drops the pending question.
browser_cancel :: (ed: *Editor) {
    b := *ed.browser;
    if b.pending == .NONE return;

    b.pending = .NONE;
    set_string(*b.pending_key, "");
    browser_changed(ed);
}

// The text of the pending question.
browser_question :: (ed: *Editor) -> string {
    b := *ed.browser;
    index := find_item(b, b.pending_key);
    name := ifx index >= 0 then b.items[index].name else b.pending_key;

    if #complete b.pending == {
        case .DELETE; return tprint("Delete '%'?", name);
        case .LOAD_SCENE; return tprint("Load '%' and discard the open scene?", name);
        case .OPEN_SCENE; return tprint("Load '%' and discard the open scene?", Fs.file_name(b.pending_key));
        case .NEW_SCENE; #through;
        case .CLOSE_EDITOR; return tprint("Discard the changes to '%'?", scene_title(ed));
        case .NONE; return "";
    }
}

// --- Opening ---

// Opens an item the way a double click does: a folder is entered; a scene file asks before it
// replaces the open scene; a file of an asset type that loads from files is imported;
// other files have their path logged.
browser_open :: (ed: *Editor, key: string) -> Open_Result {
    b := *ed.browser;
    index := find_item(b, key);

    if index < 0 return .NOTHING;

    item := b.items[index];

    if item.origin == .GROUP {
        browser_navigate_scene(ed, cast(s32) item.asset.index);
        return .NAVIGATED;
    }

    if item.type == .FOLDER {
        browser_navigate(ed, copy_string(item.path,, temp));
        return .NAVIGATED;
    }

    if item.origin == .SCENE return .NOTHING;

    if item.type == {
        case .SCENE;
            browser_ask(ed, .LOAD_SCENE, item.key);
            return .CONFIRM;

        case .ASSET;
            if item.asset.load_file return import_file(ed, item);

        case; // other files are only shown, below
    }

    full := Fs.join(b.root, item.path);

    log("%", full);
    browser_say(ed, "%", full);

    return .SHOWN;
}

// Loads an asset file into the game's assets. A file under the asset root is named by its path from
// there, as scenes name it.
import_file :: (ed: *Editor, item: Browser_Item) -> Open_Result {
    assets := *ed.game.assets;
    path := copy_string(Fs.join(ed.browser.root, item.path),, temp);
    saved := assets.root;

    relative, inside := Fs.relative_to(path, saved);

    if inside && Fs.is_within(path, saved) {
        path = copy_string(relative,, temp);
    } else {
        assets.root = "."; // the path already has the browser's root in it
    }

    defer assets.root = saved;

    if !load_asset_file(assets, item.asset, path) {
        browser_say(ed, "could not import '%'", item.name);
        return .FAILED;
    }

    log("imported %", item.name);
    browser_say(ed, "imported %", item.name);
    browser_refresh(ed);

    return .IMPORTED;
}

// Opens a scene file (the key of a DISK item), as File > Open does.
browser_load_scene :: (ed: *Editor, key: string) -> bool {
    b := *ed.browser;
    index := find_item(b, key);

    if index < 0 return false;

    name := copy_string(b.items[index].name,, temp);
    path := copy_string(Fs.join(b.root, b.items[index].path),, temp);
    result := open_scene_file(ed, path);

    if !result.ok {
        browser_say(ed, "cannot load '%': %", path, result.error);
        return false;
    }

    if result.warnings {
        browser_say(ed, "loaded % with % warning%: see the Console", name, result.warnings, ifx result.warnings == 1 then "" else "s");
    } else {
        browser_say(ed, "loaded %", name);
    }

    return true;
}

// The text of the status line: how many items, and the selection with its size.
browser_status :: (ed: *Editor) -> string {
    b := *ed.browser;
    count := b.view.count;
    text := tprint("% item%", count, ifx count == 1 then "" else "s");

    item := browser_selected(ed);

    if item {
        size := ifx item.origin == .DISK && item.type != .FOLDER then format_size(item.size) else item.detail;
        text = tprint("%   %   %", text, item.name, ifx size.count then tprint("(%)", size) else "");
    }

    return text;
}

// A byte count for people: "812 B", "4.2 KB", "1.5 MB".
format_size :: (bytes: s64) -> string {
    if bytes < 1024 return tprint("% B", bytes);

    unit := "KB";
    value := cast(float) bytes / 1024;

    if bytes >= 1024 * 1024 * 1024 {
        unit = "GB";
        value = cast(float) bytes / (1024 * 1024 * 1024);
    } else if bytes >= 1024 * 1024 {
        unit = "MB";
        value = cast(float) bytes / (1024 * 1024);
    }

    tenths := cast(s64) (value * 10);

    return tprint("%.% %", tenths / 10, tenths % 10, unit);
}
