// Editor plugins: the files under a project's `editor/` folder extend the editor the way its `scripts/` extend the
// game. Notes on procedures and structs say what each one is (see modules/Script_Build/plugins.jai); the build writes a
// `register_editor_plugins` that calls the `register_*` procedures below, and the editor keeps what they hand it:
// commands (menu and palette), panes (docked), tools (viewport), inspectors (a component's card) and hooks.
//
// A plugin built into the editor registers once. A plugin loaded as a library (hot reload) registers again each
// time the library is replaced: an entry with the same id takes the new procedures over and keeps what the editor
// holds for it (a pane's state and dock position, the active tool), and what the new library no longer declares
// goes away when the old library is unloaded. Everything a plugin does through the editor API (plugin_api.jai) is
// recorded for undo: the editor opens one undo group around each command, hook, tool stroke and inspector edit.

// Points of the editor's life that plugins can hook.
Plugin_Hook :: enum u8 {
    SELECTION_CHANGED; // the selection became another set of entities
    SCENE_OPENED; // a scene was opened, or a new one made (the path is "")
    SCENE_SAVED;
    BEFORE_PLAY; // play is about to start: the scene is saved and not yet running
    AFTER_PLAY; // play stopped and the scene was put back
    ENTITY_CREATED; // an entity was made through the editor (create, duplicate, a plugin's spawn)
    ENTITY_DESTROYED; // an entity was deleted through the editor
}

// What a viewport tool is told about the pointer.
Tool_Input :: struct {
    x: float; // the pointer in viewport pixels
    y: float;
    ray: Ray3; // from the camera through the pointer, in the world
    mods: Modifiers;
}

// What a viewport tool draws with, in `draw`: lines and text over the view, in world positions. Nothing is kept
// between frames: draw everything each time.
Tool_Canvas :: struct {
    ed: *Editor;
}

// A command a plugin declares.
Command_Spec :: struct {
    id: string; // stable: the procedure's name
    label: string; // what menus and the palette show
    shortcut: string; // "Ctrl+Shift+S", or ""
    run: (ed: *Editor);
    file: string;
    line: s32;
}

// A pane a plugin declares: `type` is its state, made by the editor and passed to `draw`.
Pane_Spec :: struct {
    id: string; // stable: the layout file names the pane by it
    title: string;
    type: Type;
    draw: (data: *void, ed: *Editor);
    file: string;
    line: s32;
}

// A viewport tool a plugin declares: `type` is its state, made by the editor. Every procedure is optional.
Tool_Spec :: struct {
    id: string;
    label: string;
    type: Type;
    hover: (data: *void, ed: *Editor, input: Tool_Input); // the pointer moved with no button down
    press: (data: *void, ed: *Editor, input: Tool_Input); // the left button went down
    drag: (data: *void, ed: *Editor, input: Tool_Input); // the pointer moved with it down
    release: (data: *void, ed: *Editor, input: Tool_Input);
    draw: (data: *void, ed: *Editor, canvas: *Tool_Canvas);
    file: string;
    line: s32;
}

// A custom inspector card body for one component type. `draw` gets a copy of the component; it returns whether the
// editor should also show the default field list under it.
Inspector_Spec :: struct {
    type: Type;
    draw: (data: *void, ed: *Editor, entity: Entity) -> bool;
    file: string;
    line: s32;
}

// A key and the modifiers that run a command.
Shortcut :: struct {
    key: Key_Code;
    ctrl: bool;
    shift: bool;
    alt: bool;
}

Plugin_Command :: struct {
    ed: *Editor;
    id: string; // owned
    label: string; // owned
    shortcut_text: string; // owned
    shortcut: Shortcut;
    has_shortcut: bool;
    run: (ed: *Editor);
    file: string; // owned
    line: s32;
    library: s32;
}

// A member of a pane's or tool's state, kept to carry the state over a reload: the old library's type information is
// gone by then.
Plugin_Member :: struct {
    name: string; // owned
    offset: s64;
    size: s64;
    shape: u64;
}

// The state a pane or a tool owns: bytes made from a struct, and what describes their layout.
Plugin_State :: struct {
    data: *void;
    size: s64;
    members: [..] Plugin_Member;
    shape: u64;
}

Plugin_Pane :: struct {
    ed: *Editor;
    id: string; // owned
    title: string; // owned
    draw: (data: *void, ed: *Editor);
    state: Plugin_State;
    dock_dirty: bool; // the dock does not have its title and builder yet
    every_frame: bool; // `draw` asked to run every frame
    file: string; // owned
    line: s32;
    library: s32;
}

Plugin_Tool :: struct {
    ed: *Editor;
    id: string; // owned
    label: string; // owned
    hover: (data: *void, ed: *Editor, input: Tool_Input);
    press: (data: *void, ed: *Editor, input: Tool_Input);
    drag: (data: *void, ed: *Editor, input: Tool_Input);
    release: (data: *void, ed: *Editor, input: Tool_Input);
    draw: (data: *void, ed: *Editor, canvas: *Tool_Canvas);
    state: Plugin_State;
    file: string; // owned
    line: s32;
    library: s32;
}

Plugin_Inspector :: struct {
    component: s32; // the component's id
    draw: (data: *void, ed: *Editor, entity: Entity) -> bool;
    file: string; // owned
    line: s32;
    library: s32;
}

Plugin_Hook_Entry :: struct {
    kind: Plugin_Hook;
    run: (ed: *Editor);
    run_scene: (ed: *Editor, path: string);
    run_entity: (ed: *Editor, entity: Entity);
    library: s32;
}

// A loaded library's claim on the editor: when the game drops the library, its entries go. The entries the library
// replaced are shelved here as they were (a registration with the id of an entry that is already there changes it in
// place), so that a load that fails puts them back.
Plugin_Link :: struct {
    ed: *Editor; // null once the editor is closed
    generation: s32;
    commands: [..] *Plugin_Command; // shelved: owned entries, not in the editor's lists
    panes: [..] *Plugin_Pane;
    tools: [..] *Plugin_Tool;
    inspectors: [..] *Plugin_Inspector;
}

// A line the tool canvas collected, in viewport pixels.
Tool_Text :: struct {
    position: Vec2;
    text: string; // owned
    color: Color;
}

// What the editor keeps of its plugins (`Editor.plugins`).
Editor_Plugins :: struct {
    commands: [..] *Plugin_Command;
    panes: [..] *Plugin_Pane;
    tools: [..] *Plugin_Tool;
    inspectors: [..] *Plugin_Inspector;
    hooks: [..] Plugin_Hook_Entry;
    links: [..] *Plugin_Link;
    layout: u64; // `Editor`'s shape in the program; a plugin library must agree
    epoch: s64; // bumped whenever the set of entries changes: panes and cards built from them are built again
    active_tool: *Plugin_Tool;
    pressed: bool; // the active tool has the left button down
    stroke_open: bool; // an undo group is open for the tool's stroke
    shapes: [..] Gizmo_Shape; // the active tool's drawing, in viewport pixels
    texts: [..] Tool_Text;
    hook_depth: s32; // hooks do not call hooks
    drawing: *Plugin_Pane; // the pane whose `draw` is running
    quiet: bool; // panes and inspectors build nothing (see `quiet_plugins`)
    retired: [..] *Plugin_Pane; // panes whose library went: the dock still holds them until `sync_plugin_panes`
    removed: [..] *Plugin_Pane; // panes the dock has let go of: freed at the next `sync_plugin_panes`, after a frame in which no widget reads them
    pane_build: (pane: *Plugin_Pane); // the program's `plugin_pane_build`: a library must not hand its own copy to the dock
    implicit_group: bool; // the API opened an undo group for what a handler does; the next frame closes it
    api_drag: bool; // the API opened a drag so a slider's moves are one edit
    palette: Palette;
}

// --- Registering ---

// Registers a command. A command with the same id replaces the old one; a shortcut the editor or another command uses
// is refused with a warning in the console (the command stays in the menu).
register_command :: (ed: *Editor, spec: Command_Spec) {
    link := attach_generation(ed);

    command := find_command(ed, spec.id);

    if command && link && command.library != link.generation shelve_command(link, command);

    if !command {
        command = New(Plugin_Command);
        command.ed = ed;
        command.id = copy_string(spec.id);
        array_add(*ed.plugins.commands, command);
    }

    Basic.free(command.label.data);
    Basic.free(command.shortcut_text.data);
    Basic.free(command.file.data);

    command.label = copy_string(ifx spec.label.count then spec.label else spec.id);
    command.shortcut_text = copy_string(spec.shortcut);
    command.file = copy_string(spec.file);
    command.line = spec.line;
    command.run = spec.run;
    command.library = hot_generation;
    command.has_shortcut = false;

    if spec.shortcut.count {
        shortcut, ok := parse_shortcut(spec.shortcut);
        taken := ifx ok then shortcut_owner(ed, shortcut, command) else "";

        if !ok log("Command %: '%' is not a shortcut (like Ctrl+Shift+K)", command.label, spec.shortcut, level = .WARNING);
        else if taken.count log("Command %: % is already used by %", command.label, spec.shortcut, taken, level = .WARNING);
        else {
            command.shortcut = shortcut;
            command.has_shortcut = true;
        }
    }

    plugins_changed(ed);
}

// Registers a pane and adds it to the dock (or, for a pane that is already there, keeps its place). The pane's state
// is made from `spec.type`; across a reload the fields that kept their name and type keep their values.
register_pane :: (ed: *Editor, spec: Pane_Spec) {
    link := attach_generation(ed);

    pane := find_pane(ed, spec.id);
    fresh := !pane;

    if pane && link && pane.library != link.generation shelve_pane(link, pane);

    if fresh {
        pane = New(Plugin_Pane);
        pane.ed = ed;
        pane.id = copy_string(spec.id);
        array_add(*ed.plugins.panes, pane);
    }

    Basic.free(pane.title.data);
    Basic.free(pane.file.data);

    pane.title = copy_string(ifx spec.title.count then spec.title else spec.id);
    pane.file = copy_string(spec.file);
    pane.line = spec.line;
    pane.draw = spec.draw;
    pane.library = hot_generation;

    make_state(*pane.state, spec.type);

    // The dock is the program's: a library only says what is new, and the program tells the dock (see `sync_plugin_panes`).
    pane.dock_dirty = true;
    if !hot_generation sync_plugin_panes(ed);

    plugins_changed(ed);
}

// Registers a viewport tool. Its state is made like a pane's.
register_tool :: (ed: *Editor, spec: Tool_Spec) {
    link := attach_generation(ed);

    tool := find_tool(ed, spec.id);

    if tool && link && tool.library != link.generation shelve_tool(link, tool);

    if !tool {
        tool = New(Plugin_Tool);
        tool.ed = ed;
        tool.id = copy_string(spec.id);
        array_add(*ed.plugins.tools, tool);
    }

    Basic.free(tool.label.data);
    Basic.free(tool.file.data);

    tool.label = copy_string(ifx spec.label.count then spec.label else spec.id);
    tool.file = copy_string(spec.file);
    tool.line = spec.line;
    tool.hover = spec.hover;
    tool.press = spec.press;
    tool.drag = spec.drag;
    tool.release = spec.release;
    tool.draw = spec.draw;
    tool.library = hot_generation;

    make_state(*tool.state, spec.type);

    plugins_changed(ed);
}

// Registers the inspector card body of a component type. A type has one: a second registration replaces it.
register_inspector :: (ed: *Editor, spec: Inspector_Spec) {
    link := attach_generation(ed);

    info := component_info_of(spec.type);
    inspector: *Plugin_Inspector;

    for ed.plugins.inspectors if it.component == info.id inspector = it;

    if inspector && link && inspector.library != link.generation shelve_inspector(link, inspector);

    if !inspector {
        inspector = New(Plugin_Inspector);
        inspector.component = info.id;
        array_add(*ed.plugins.inspectors, inspector);
    }

    Basic.free(inspector.file.data);

    inspector.file = copy_string(spec.file);
    inspector.line = spec.line;
    inspector.draw = spec.draw;
    inspector.library = hot_generation;

    plugins_changed(ed);
}

// Registers a procedure for a hook that tells nothing but that it happened.
register_hook :: (ed: *Editor, kind: Plugin_Hook, run: (ed: *Editor)) {
    add_hook(ed, .{ kind = kind, run = run });
}

// Registers a procedure for a hook of a scene: it gets the scene's path.
register_scene_hook :: (ed: *Editor, kind: Plugin_Hook, run: (ed: *Editor, path: string)) {
    add_hook(ed, .{ kind = kind, run_scene = run });
}

// Registers a procedure for a hook of an entity.
register_entity_hook :: (ed: *Editor, kind: Plugin_Hook, run: (ed: *Editor, entity: Entity)) {
    add_hook(ed, .{ kind = kind, run_entity = run });
}

// --- Dispatch ---

// Runs a command by its id inside one undo step. Returns false when there is no such command.
run_command :: (ed: *Editor, id: string) -> bool {
    command := find_command(ed, id);
    if !command return false;

    run_plugin_command(ed, command);

    return true;
}

// Runs a command as one undo step named after it.
run_plugin_command :: (ed: *Editor, command: *Plugin_Command) {
    end_plugin_actions(ed);
    begin_group_named(ed, command.label);
    command.run(ed);
    end_group(ed);
}

// The command a key press runs, if any.
shortcut_command :: (ed: *Editor, key: Key_Code, mods: Modifiers) -> *Plugin_Command {
    for ed.plugins.commands {
        if it.has_shortcut && same_shortcut(it.shortcut, key_shortcut(key, mods)) return it;
    }

    return null;
}

same_shortcut :: (a: Shortcut, b: Shortcut) -> bool {
    return a.key == b.key && a.ctrl == b.ctrl && a.shift == b.shift && a.alt == b.alt;
}

key_shortcut :: (key: Key_Code, mods: Modifiers) -> Shortcut {
    return .{ key = key, ctrl = primary_held(mods), shift = mods.shift, alt = mods.alt };
}

// Tells the plugins a hook happened. A hook that changes the scene does it in the undo step of what caused the hook,
// or in a step of its own when nothing was going on; what it does is not hooked again.
fire_hook :: (ed: *Editor, kind: Plugin_Hook) {
    fire(ed, kind, "", NO_ENTITY);
}

fire_scene_hook :: (ed: *Editor, kind: Plugin_Hook, path: string) {
    fire(ed, kind, path, NO_ENTITY);
}

fire_entity_hook :: (ed: *Editor, kind: Plugin_Hook, entity: Entity) {
    fire(ed, kind, "", entity);
}

// --- Tools ---

// Makes a tool the active one: the left button in the viewport goes to it. Returns false when there is no such tool.
activate_tool :: (ed: *Editor, id: string) -> bool {
    tool := find_tool(ed, id);
    if !tool return false;

    set_active_tool(ed, tool);

    return true;
}

// Gives the left button back to selecting and the gizmo.
deactivate_tool :: (ed: *Editor) {
    set_active_tool(ed, null);
}

// Activates a tool, or deactivates it when it is the active one.
toggle_tool :: (tool: *Plugin_Tool) {
    set_active_tool(tool.ed, ifx tool.ed.plugins.active_tool == tool then null else tool);
}

// The id of the active tool, or "".
active_tool_id :: (ed: *Editor) -> string {
    return ifx ed.plugins.active_tool then ed.plugins.active_tool.id else "";
}

// A pointer event for the active tool: `kind` is `.DOWN`, `.MOVE` or `.UP` of the left button. Returns whether the
// tool took it; a press the tool takes opens an undo step that the release closes.
tool_event :: (ed: *Editor, kind: Gpu_View_Event_Kind, x: float, y: float, mods: Modifiers) -> bool {
    plugins := *ed.plugins;
    tool := plugins.active_tool;

    if !tool return false;

    input := Tool_Input.{ x = x, y = y, mods = mods };
    input.ray = camera_pixel_ray(ed.camera, ed.viewport.width, ed.viewport.height, x, y);

    if kind == {
        case .DOWN;
            if !plugins.pressed {
                end_plugin_actions(ed);
                plugins.pressed = true;
                begin_group_named(ed, tool.label);
                plugins.stroke_open = true;
                if tool.press tool.press(tool.state.data, ed, input);
            }

        case .MOVE;
            if plugins.pressed {
                if tool.drag tool.drag(tool.state.data, ed, input);
            } else if tool.hover {
                tool.hover(tool.state.data, ed, input);
            }

        case .UP;
            if plugins.pressed {
                if tool.release tool.release(tool.state.data, ed, input);
                end_tool_stroke(ed);
            }

        case; return false;
    }

    return true;
}

// Builds what the active tool draws (`overlay_key` and the viewport's paint call it): fills `shapes` and `texts` in
// viewport pixels.
build_tool_shapes :: (ed: *Editor) {
    plugins := *ed.plugins;

    plugins.shapes.count = 0;
    for plugins.texts Basic.free(it.text.data);

    plugins.texts.count = 0;

    tool := plugins.active_tool;
    if !tool || !tool.draw return;

    canvas := Tool_Canvas.{ ed };

    tool.draw(tool.state.data, ed, *canvas);
}

// A plugin's inspector for one component: its widgets, built again when a value changes or the plugins are
// replaced. Returns whether the default fields follow it.
plugin_inspector_body :: (ed: *Editor, inspector: *Plugin_Inspector, e: Entity) -> bool {
    value := component_pointer(*ed.game.world, e, inspector.component);
    if !value || ed.plugins.quiet return true;

    // The draw procedure builds widgets now; its answer is read now too, since the card is built once per rebuild.
    return inspector.draw(value, ed, e);
}

// Whether any plugin has widgets in the UI: a pane (a card of the inspector is built from the same registry).
has_plugin_widgets :: (ed: *Editor) -> bool {
    return ed.plugins.panes.count > 0 || ed.plugins.inspectors.count > 0;
}

// While quiet the plugins' panes and inspectors build nothing. The editor does it for the frame before a plugin library
// is replaced, so no widget outlives the library that made it.
quiet_plugins :: (ed: *Editor, quiet: bool) {
    ed.plugins.quiet = quiet;
    plugins_changed(ed);
}

// --- Finding ---

find_command :: (ed: *Editor, id: string) -> *Plugin_Command {
    for ed.plugins.commands if it.id == id return it;
    return null;
}

find_pane :: (ed: *Editor, id: string) -> *Plugin_Pane {
    for ed.plugins.panes if it.id == id return it;
    return null;
}

find_tool :: (ed: *Editor, id: string) -> *Plugin_Tool {
    for ed.plugins.tools if it.id == id return it;
    return null;
}

find_inspector :: (ed: *Editor, component: s32) -> *Plugin_Inspector {
    for ed.plugins.inspectors if it.component == component return it;
    return null;
}

// --- Shortcuts ---

// Reads "Ctrl+Shift+K" (any order, any case): the modifiers Ctrl, Shift and Alt, then one key (a letter, a digit or F1
// to F12). Returns false for anything else.
parse_shortcut :: (text: string) -> Shortcut, bool {
    shortcut: Shortcut;
    key_set := false;
    start := 0;

    for 0..text.count {
        if it < text.count && text[it] != #char "+" continue;

        part := to_lower_copy(slice(text, start, it - start),, temp);

        start = it + 1;

        if part == "ctrl" || part == "cmd" shortcut.ctrl = true;
        else if part == "shift" shortcut.shift = true;
        else if part == "alt" shortcut.alt = true;
        else if key_set return .{}, false;
        else if part.count == 1 && ((part[0] >= #char "a" && part[0] <= #char "z") || (part[0] >= #char "0" && part[0] <= #char "9")) {
            shortcut.key = cast(Key_Code) (part[0] - ifx part[0] >= #char "a" then 32 else 0);
            key_set = true;
        } else if part.count >= 2 && part[0] == #char "f" && part.count <= 3 {
            number := 0;

            for index: 1..part.count - 1 {
                if part[index] < #char "0" || part[index] > #char "9" return .{}, false;
                number = number * 10 + part[index] - #char "0";
            }

            if number < 1 || number > 12 return .{}, false;

            shortcut.key = cast(Key_Code) (cast(u32) Key_Code.F1 + number - 1);
            key_set = true;
        } else {
            return .{}, false;
        }
    }

    return shortcut, key_set;
}

// Who already uses a shortcut: "the editor", another command's label, or "".
shortcut_owner :: (ed: *Editor, shortcut: Shortcut, except: *Plugin_Command) -> string {
    if builtin_shortcut(shortcut) return "the editor";

    for ed.plugins.commands {
        if it != except && it.has_shortcut && same_shortcut(it.shortcut, shortcut) return it.label;
    }

    return "";
}

// Whether the editor's own keys use a shortcut (`editor_shortcut`).
builtin_shortcut :: (shortcut: Shortcut) -> bool {
    letter := cast(u32) shortcut.key;

    if shortcut.ctrl && !shortcut.alt {
        for string.["Z", "Y", "D", "A", "S", "O", "N", "P", "R"] if letter == it[0] return true;
        if shortcut.shift && letter == #char "K" return true; // the palette
        return false;
    }

    if shortcut.ctrl || shortcut.shift || shortcut.alt return false;

    for string.["Q", "W", "E", "R", "X", "F"] if letter == it[0] return true;

    return shortcut.key == .ESCAPE || shortcut.key == .DELETE || shortcut.key == .F1 || shortcut.key == .F2;
}

// "Ctrl+Shift+S" as the menus show it.
shortcut_text :: (command: *Plugin_Command) -> string {
    return command.shortcut_text;
}

// --- The editor's part ---

// Tells the dock about the panes that were registered, and drops the ones that went. It runs in the program: widgets and
// timers the dock makes must not come from a library's copy of the UI, which goes away.
sync_plugin_panes :: (ed: *Editor) {
    plugins := *ed.plugins;

    // A widget built before the removal may still run once in the frame that follows it.
    for plugins.removed free_pane(it);

    plugins.removed.count = 0;

    for plugins.retired {
        if ed.dock dock_remove_pane(ed.dock, it.id);
        array_add(*plugins.removed, it);
    }

    plugins.retired.count = 0;

    for plugins.panes {
        if !it.dock_dirty continue;

        it.dock_dirty = false;
        if ed.dock dock_pane(ed.dock, it.id, it.title, it, plugins.pane_build);
    }
}

// What a plugin library compares with: the shape of `Editor` in the program. A library built from other editor sources
// would read the wrong bytes, so it refuses to attach.
plugin_layout_stamp :: () -> u64 {
    return shape_hash(type_info(Editor));
}

// Whether a library built from this copy of the editor may use the editor `ed` (the program's).
plugin_compatible :: (ed: *Editor) -> bool {
    return ed != null && ed.plugins.layout == plugin_layout_stamp();
}

// The edits a handler made (`open_implicit_group` in plugin_api.jai) are one undo step, and a drag a plugin's slider
// started ends with the button. The editor calls it at the start of every frame.
end_plugin_actions :: (ed: *Editor) {
    plugins := *ed.plugins;

    if plugins.implicit_group {
        plugins.implicit_group = false;
        end_group(ed);
    }

    if plugins.api_drag && !(ed.ui && ed.ui.pressed) {
        plugins.api_drag = false;
        end_drag(ed);
    }
}

// Releases everything plugins hold. The libraries' memory is not touched: they belong to the game.
free_editor_plugins :: (ed: *Editor) {
    plugins := *ed.plugins;

    // The game closes a library's link when it drops the library, which may come after the editor is gone.
    for plugins.links it.ed = null;

    for plugins.commands {
        Basic.free(it.id.data);
        Basic.free(it.label.data);
        Basic.free(it.shortcut_text.data);
        Basic.free(it.file.data);
        Basic.free(it);
    }

    for plugins.panes free_pane(it);
    for plugins.tools free_tool(it);

    for plugins.inspectors {
        Basic.free(it.file.data);
        Basic.free(it);
    }

    for plugins.texts Basic.free(it.text.data);

    for plugins.retired free_pane(it);
    for plugins.removed free_pane(it);

    array_free(plugins.retired);
    array_free(plugins.removed);
    array_free(plugins.commands);
    array_free(plugins.panes);
    array_free(plugins.tools);
    array_free(plugins.inspectors);
    array_free(plugins.hooks);
    array_free(plugins.links);
    array_free(plugins.shapes);
    array_free(plugins.texts);
    free_palette(*plugins.palette);
}

// What a plugin's widgets were built from: they are built again when it changes. `frame` is the frame number for a pane
// that wants every frame, else 0.
plugin_key :: (ed: *Editor, frame: s64) -> u64 {
    h: u64 = HASH_SEED;

    fold :: (value: $T) #expand {
        h = hash_bytes(h, *value, size_of(T));
    }

    fold(ed.plugins.epoch);
    fold(ed.structure_rev);
    fold(ed.selection_rev);
    fold(frame);

    return h;
}

// The pane's widgets: the plugin's `draw`, built again when the scene's structure or the selection changes, when the set
// of plugins changes (a reload leaves no widget pointing into the library it replaced) and, for a pane that asked,
// every frame. A value that changes under it (an edit, an undo) does not build it again, so a slider is not taken from
// under the pointer: a label that shows a value reads it inside a function that calls `watch_values`.
plugin_pane_build :: (pane: *Plugin_Pane) {
    for column(.{ grow = 1 }) {
        each(pane, (pane: *Plugin_Pane) -> int {
            get(pane.ed.structure_signal);
            get(pane.ed.frame_signal);
            return 1;
        }, (pane: *Plugin_Pane, index: int) -> u64 {
            return plugin_key(pane.ed, ifx pane.every_frame then pane.ed.frames else 0);
        }, (pane: *Plugin_Pane, item: *Each_Item) {
            for scroll(.{ grow = 1 }) {
                for column(.{ gap = 6, padding = 8 }) {
                    if !pane.ed.plugins.quiet && pane.draw {
                        pane.every_frame = false;
                        pane.ed.plugins.drawing = pane;
                        pane.draw(pane.state.data, pane.ed);
                        pane.ed.plugins.drawing = null;
                    }
                }
            }
        });
    }
}

// Ends the left button's stroke of the active tool: the undo step closes.
end_tool_stroke :: (ed: *Editor) {
    plugins := *ed.plugins;

    plugins.pressed = false;

    if plugins.stroke_open {
        plugins.stroke_open = false;
        end_group(ed);
    }
}

#scope_file

// The first registration of a library tells the game to let the editor know when the library goes, or when its load is
// refused. Returns the library's link, or null for a registration made by the program itself.
attach_generation :: (ed: *Editor) -> *Plugin_Link {
    generation := hot_generation;
    if !generation return null;

    for ed.plugins.links if it.generation == generation return it;

    link := New(Plugin_Link);
    link.ed = ed;
    link.generation = generation;
    array_add(*ed.plugins.links, link);

    add_service(ed.game, "editor plugins", link, (game: *Game, data: *void) {
        release_link(cast(*Plugin_Link) data, false);
    }, (game: *Game, data: *void) {
        release_link(cast(*Plugin_Link) data, true);
    });

    return link;
}

// The library of a link goes. A refused load (`refused`) first puts back what it replaced; the entries it added go
// either way, and what was shelved is freed.
release_link :: (link: *Plugin_Link, refused: bool) {
    ed := link.ed;

    if ed {
        if refused restore_shelved(link);

        drop_generation_entries(ed, link.generation);

        for ed.plugins.links if it == link {
            array_unordered_remove_by_index(*ed.plugins.links, it_index);
            break;
        }
    }

    for link.commands free_command(it);
    for link.panes free_pane(it);
    for link.tools free_tool(it);
    for link.inspectors free_inspector(it);

    array_free(link.commands);
    array_free(link.panes);
    array_free(link.tools);
    array_free(link.inspectors);

    Basic.free(link);
}

// Puts every entry the library replaced back where it was. An entry the library has since taken out stays gone.
restore_shelved :: (link: *Plugin_Link) {
    ed := link.ed;

    for saved: link.commands {
        command := find_command(ed, saved.id);

        if !command || command.library != link.generation {
            free_command(saved);
            continue;
        }

        free_command_fields(command);
        command.* = saved.*;
        Basic.free(saved);
    }

    for saved: link.panes {
        pane := find_pane(ed, saved.id);

        if !pane || pane.library != link.generation {
            free_pane(saved);
            continue;
        }

        free_state(*pane.state);
        free_pane_fields(pane);
        pane.* = saved.*;
        Basic.free(saved);
    }

    for saved: link.tools {
        tool := find_tool(ed, saved.id);

        if !tool || tool.library != link.generation {
            free_tool(saved);
            continue;
        }

        free_state(*tool.state);
        free_tool_fields(tool);
        tool.* = saved.*;
        Basic.free(saved);
    }

    for saved: link.inspectors {
        inspector := find_inspector(ed, saved.component);

        if !inspector || inspector.library != link.generation {
            free_inspector(saved);
            continue;
        }

        free_inspector_fields(inspector);
        inspector.* = saved.*;
        Basic.free(saved);
    }

    array_reset(*link.commands);
    array_reset(*link.panes);
    array_reset(*link.tools);
    array_reset(*link.inspectors);
}

// Moves what a command was into the link's shelf; the command keeps its id and gets empty fields for the library to fill.
shelve_command :: (link: *Plugin_Link, command: *Plugin_Command) {
    saved := New(Plugin_Command);
    saved.* = command.*;

    command.id = copy_string(saved.id);
    command.label = "";
    command.shortcut_text = "";
    command.file = "";

    array_add(*link.commands, saved);
}

// Like `shelve_command`; the pane keeps a copy of its state so the new library's state is made from it.
shelve_pane :: (link: *Plugin_Link, pane: *Plugin_Pane) {
    saved := New(Plugin_Pane);
    saved.* = pane.*;

    pane.id = copy_string(saved.id);
    pane.title = "";
    pane.file = "";
    pane.state = copy_state(saved.state);

    array_add(*link.panes, saved);
}

shelve_tool :: (link: *Plugin_Link, tool: *Plugin_Tool) {
    saved := New(Plugin_Tool);
    saved.* = tool.*;

    tool.id = copy_string(saved.id);
    tool.label = "";
    tool.file = "";
    tool.state = copy_state(saved.state);

    array_add(*link.tools, saved);
}

shelve_inspector :: (link: *Plugin_Link, inspector: *Plugin_Inspector) {
    saved := New(Plugin_Inspector);
    saved.* = inspector.*;

    inspector.file = "";

    array_add(*link.inspectors, saved);
}

// Removes what the library of a generation registered and the next one did not register again.
drop_generation_entries :: (ed: *Editor, generation: s32) {
    plugins := *ed.plugins;

    i := plugins.commands.count - 1;

    while i >= 0 {
        command := plugins.commands[i];

        if command.library == generation {
            free_command(command);
            array_ordered_remove_by_index(*plugins.commands, i);
        }

        i -= 1;
    }

    i = plugins.panes.count - 1;

    while i >= 0 {
        pane := plugins.panes[i];

        if pane.library == generation {
            // The dock holds the pane until the program takes it out: it draws nothing meanwhile.
            pane.draw = null;
            array_add(*plugins.retired, pane);
            array_ordered_remove_by_index(*plugins.panes, i);
        }

        i -= 1;
    }

    i = plugins.tools.count - 1;

    while i >= 0 {
        tool := plugins.tools[i];

        if tool.library == generation {
            if plugins.active_tool == tool set_active_tool(ed, null);

            free_tool(tool);
            array_ordered_remove_by_index(*plugins.tools, i);
        }

        i -= 1;
    }

    i = plugins.inspectors.count - 1;

    while i >= 0 {
        inspector := plugins.inspectors[i];

        if inspector.library == generation {
            free_inspector(inspector);
            array_ordered_remove_by_index(*plugins.inspectors, i);
        }

        i -= 1;
    }

    i = plugins.hooks.count - 1;

    while i >= 0 {
        if plugins.hooks[i].library == generation array_ordered_remove_by_index(*plugins.hooks, i);
        i -= 1;
    }

    plugins_changed(ed);
}

plugins_changed :: (ed: *Editor) {
    ed.plugins.epoch += 1;
    bump_structure(ed);
}

add_hook :: (ed: *Editor, entry: Plugin_Hook_Entry) {
    attach_generation(ed);

    hook := entry;
    hook.library = hot_generation;

    array_add(*ed.plugins.hooks, hook);
}

fire :: (ed: *Editor, kind: Plugin_Hook, path: string, entity: Entity) {
    plugins := *ed.plugins;

    if plugins.hook_depth > 0 return;

    // The hook list may change while a hook runs (a library reloads): walk a copy of the procedures.
    count := 0;
    for plugins.hooks if it.kind == kind count += 1;
    if !count return;

    plugins.hook_depth += 1;
    begin_group(ed);

    for plugins.hooks {
        if it.kind != kind continue;

        if it.run it.run(ed);
        else if it.run_scene it.run_scene(ed, path);
        else if it.run_entity it.run_entity(ed, entity);
    }

    end_group(ed);
    plugins.hook_depth -= 1;
}

set_active_tool :: (ed: *Editor, tool: *Plugin_Tool) {
    plugins := *ed.plugins;
    if plugins.active_tool == tool return;

    end_tool_stroke(ed);
    plugins.active_tool = tool;
    bump_structure(ed);
}

free_command :: (command: *Plugin_Command) {
    free_command_fields(command);
    Basic.free(command);
}

// Frees the strings a command owns.
free_command_fields :: (command: *Plugin_Command) {
    Basic.free(command.id.data);
    Basic.free(command.label.data);
    Basic.free(command.shortcut_text.data);
    Basic.free(command.file.data);
}

free_inspector :: (inspector: *Plugin_Inspector) {
    free_inspector_fields(inspector);
    Basic.free(inspector);
}

free_inspector_fields :: (inspector: *Plugin_Inspector) {
    Basic.free(inspector.file.data);
}

free_pane :: (pane: *Plugin_Pane) {
    free_state(*pane.state);
    free_pane_fields(pane);
    Basic.free(pane);
}

free_pane_fields :: (pane: *Plugin_Pane) {
    Basic.free(pane.id.data);
    Basic.free(pane.title.data);
    Basic.free(pane.file.data);
}

free_tool :: (tool: *Plugin_Tool) {
    free_state(*tool.state);
    free_tool_fields(tool);
    Basic.free(tool);
}

free_tool_fields :: (tool: *Plugin_Tool) {
    Basic.free(tool.id.data);
    Basic.free(tool.label.data);
    Basic.free(tool.file.data);
}

free_state :: (state: *Plugin_State) {
    Basic.free(state.data);
    for state.members Basic.free(it.name.data);
    array_free(state.members);
    state.* = .{};
}

// A copy of a state that owns its own bytes and names.
copy_state :: (state: Plugin_State) -> Plugin_State {
    copy := state;

    copy.data = alloc(max(state.size, 1));
    memcpy(copy.data, state.data, state.size);

    members: [..] Plugin_Member;

    copy.members = members;
    for state.members array_add(*copy.members, .{ copy_string(it.name), it.offset, it.size, it.shape });

    return copy;
}

// Makes the state of a struct type: new bytes with the struct's defaults, then, when there were old ones, the fields
// that kept their name and shape copied over from them.
make_state :: (state: *Plugin_State, type: Type) {
    info := cast(*Type_Info_Struct) type;
    shape := shape_hash(cast(*Type_Info) info);

    if state.data && state.shape == shape return; // the same layout: the state stays

    old := state.*;
    fresh: Plugin_State;

    fresh.size = info.runtime_size;
    fresh.shape = shape;
    fresh.data = alloc(max(fresh.size, 1));

    if info.initializer info.initializer(fresh.data);
    else memset(fresh.data, 0, max(fresh.size, 1));

    for info.members {
        if it.offset_in_bytes < 0 continue;
        array_add(*fresh.members, .{ copy_string(it.name), it.offset_in_bytes, it.type.runtime_size, shape_hash(it.type) });
    }

    for member: fresh.members {
        for before: old.members {
            if before.name == member.name && before.shape == member.shape && before.size == member.size {
                memcpy(fresh.data + member.offset, old.data + before.offset, member.size);
                break;
            }
        }
    }

    free_state(*old);
    state.* = fresh;
}
