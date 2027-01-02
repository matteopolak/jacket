// Editor plugins: what the build finds in a project's `editor/` files and the `register_editor_plugins` it writes.
//
// A plugin is a `.jai` file under `<project>/editor/`. Notes say what each declaration is:
//
//   @Command, @Command("Label")      a procedure `(ed: *Ed.Editor)`: a menu item and a palette entry
//   @Shortcut("Ctrl+Shift+S")        with @Command: the key that runs it
//   @Pane, @Pane("Title")            a struct and a `draw :: (pane: *T, ed: *Ed.Editor)`: a dockable pane
//   @Tool, @Tool("Name")             a struct and any of `hover`, `press`, `drag`, `release` (each
//                                    `(tool: *T, ed: *Ed.Editor, input: Ed.Tool_Input)`) and `draw`
//                                    (`(tool: *T, ed: *Ed.Editor, canvas: *Ed.Tool_Canvas)`): a viewport tool
//   @Inspector                       `(value: C, ed: *Ed.Editor, entity: Entity) -> bool` for a component
//                                    type `C`: its card in the inspector (true also shows the default fields)
//   @OnSelectionChanged, @BeforePlay, @AfterPlay                       `(ed: *Ed.Editor)`
//   @OnSceneOpened, @OnSceneSaved                                      `(ed: *Ed.Editor, path: string)`
//   @OnEntityCreated, @OnEntityDestroyed                               `(ed: *Ed.Editor, entity: Entity)`
//
// The program the files join names the editor `Ed` (`Ed :: #import,dir "<editor folder>";`) and imports the engine
// without a name. The generated `register_editor_plugins :: (ed: *Ed.Editor)` registers everything the build found;
// the editor calls it once (in a program built with the plugins) or the library does when it is loaded (hot reload).
// A procedure or struct of the wrong shape is reported at its own line, like a script's `start` and `update`.

#scope_module

Reflect :: #import "Extensions/Reflect";

// Whether a note is `name`, with or without arguments. Case and `_` are not looked at.
note_is :: (text: string, name: string) -> bool {
    note, problem := Reflect.parse_note(text,, temp);

    return !problem && Reflect.same_name(note.name, name);
}

// What the build saw in the editor files.
Plugin_Seen :: struct {
    structs: [..] Plugin_Struct;
    procedures: [..] Plugin_Procedure;
}

// A struct noted `@Pane` or `@Tool`.
Plugin_Struct :: struct {
    info: *Type_Info_Struct;
    tool: bool;
    title: string; // from the note, or ""
    file: string;
    line: s32;
}

// A procedure that is a plugin entry itself (noted) or may belong to a pane or a tool (named `draw`, `hover`, ...).
Plugin_Procedure :: struct {
    header: *Code_Procedure_Header;
    notes: [..] string; // the text of each note
}

// Notes the build reads from a plugin file's procedures.
PLUGIN_PROCEDURE_NOTES :: string.["Command", "Shortcut", "Inspector", "OnSelectionChanged", "OnSceneOpened", "OnSceneSaved", "BeforePlay", "AfterPlay", "OnEntityCreated", "OnEntityDestroyed"];

// The procedures a pane or a tool pairs with its struct by their name and first argument.
PLUGIN_MEMBER_NAMES :: string.["draw", "hover", "press", "drag", "release"];

// Notes a message's declarations of the editor files.
note_plugins :: (seen: *Plugin_Seen, message: *Message_Typechecked, project: string) {
    for message.structs {
        node := it.expression;
        if !in_editor_folder(node, project) || !node.defined_type continue;

        for note: node.notes {
            is_pane := note_is(note.text, "Pane");
            is_tool := note_is(note.text, "Tool");

            if !is_pane && !is_tool continue;

            title: string;

            if is_tool {
                read := Reflect.read_note(.[note.text], Tool_Note,, temp);
                for problem: read.problems compiler_report(node.enclosing_load.fully_pathed_filename, node.l0, 1, tprint("`@Tool`: %", problem.message));
                title = read.value.title;
            } else {
                read := Reflect.read_note(.[note.text], Pane_Note,, temp);
                for problem: read.problems compiler_report(node.enclosing_load.fully_pathed_filename, node.l0, 1, tprint("`@Pane`: %", problem.message));
                title = read.value.title;
            }

            array_add(*seen.structs, .{ node.defined_type, is_tool, copy_string(title), copy_string(node.enclosing_load.fully_pathed_filename), node.l0 });
            break;
        }
    }

    for message.procedure_headers {
        header := it.expression;
        if !in_editor_folder(header, project) continue;

        entry: Plugin_Procedure;
        entry.header = header;

        for note: header.notes {
            for name: PLUGIN_PROCEDURE_NOTES {
                if note_is(note.text, name) array_add(*entry.notes, copy_string(note.text));
            }
        }

        member := false;

        for PLUGIN_MEMBER_NAMES if header.name == it member = true;

        if member && header.arguments.count {
            first := header.arguments[0].type;
            member = first && first.type == .POINTER && (cast(*Type_Info_Pointer) first).pointer_to.type == .STRUCT;
        }

        if entry.notes.count || member array_add(*seen.procedures, entry);
    }
}

// The source of `register_editor_plugins`. Entries of the wrong shape are reported and left out.
plugin_registration_code :: (seen: *Plugin_Seen, project: string) -> string {
    builder: String_Builder;

    append(*builder, "// Written by modules/Script_Build: registers every editor plugin.\n");
    append(*builder, "register_editor_plugins :: (ed: *Ed.Editor) {\n");

    for seen.procedures {
        header := it.header;
        file := relative_file(header.enclosing_load.fully_pathed_filename, project);
        place := tprint("file = \"%\", line = %", escaped(file), header.l0);

        for note: it.notes {
            if note_is(note, "Command") {
                if !has_plugin_shape(header, "Command", .[Ed_Editor], false) continue;

                label := command_label(header, note);
                if !label.count label = sentence_case(header.name);

                print_to_builder(*builder, "    Ed.register_command(ed, .{ id = \"%\", label = \"%\", shortcut = \"%\", run = %, % });\n",
                    escaped(header.name), escaped(label), escaped(shortcut_of(it)), header.name, place);
            } else if note_is(note, "Inspector") {
                if !has_plugin_shape(header, "Inspector", .["", Ed_Editor, "Entity"], true) continue;

                component := header.arguments[0].type;

                if component.type != .STRUCT {
                    report_plugin(header, "Inspector", "its first argument must be a component struct, passed by value");
                    continue;
                }

                name := (cast(*Type_Info_Struct) component).name;

                print_to_builder(*builder, "    Ed.register_inspector(ed, .{ type = %, draw = (data: *void, ed: *Ed.Editor, entity: Entity) -> bool { return %((cast(*%) data).*, ed, entity); }, % });\n",
                    name, header.name, name, place);
            } else {
                hook := hook_of(note);
                if !hook continue;

                if hook.entity {
                    if !has_plugin_shape(header, note, .[Ed_Editor, "Entity"], false) continue;
                    print_to_builder(*builder, "    Ed.register_entity_hook(ed, .%, %);\n", hook.name, header.name);
                } else if hook.path {
                    if !has_plugin_shape(header, note, .[Ed_Editor, "string"], false) continue;
                    print_to_builder(*builder, "    Ed.register_scene_hook(ed, .%, %);\n", hook.name, header.name);
                } else {
                    if !has_plugin_shape(header, note, .[Ed_Editor], false) continue;
                    print_to_builder(*builder, "    Ed.register_hook(ed, .%, %);\n", hook.name, header.name);
                }
            }
        }
    }

    for plugin: seen.structs {
        name := plugin.info.name;
        file := relative_file(plugin.file, project);
        title := ifx plugin.title.count then plugin.title else sentence_case(name);
        id := lower_case(name);
        found := false;

        if plugin.tool {
            print_to_builder(*builder, "    Ed.register_tool(ed, .{ id = \"%\", label = \"%\", type = %, file = \"%\", line = %", escaped(id), escaped(title), name, escaped(file), plugin.line);

            for member: seen.procedures {
                header := member.header;
                if !is_member_of(header, plugin.info) continue;

                found = true;

                if header.name == "draw" {
                    if !has_plugin_shape(header, "Tool", .[Pointer_Of_Struct, Ed_Editor, "*Tool_Canvas"], false) continue;
                    print_to_builder(*builder, ",\n        draw = (data: *void, ed: *Ed.Editor, canvas: *Ed.Tool_Canvas) { draw(cast(*%) data, ed, canvas); }", name);
                } else if header.name == "hover" || header.name == "press" || header.name == "drag" || header.name == "release" {
                    if !has_plugin_shape(header, "Tool", .[Pointer_Of_Struct, Ed_Editor, "Tool_Input"], false) continue;
                    print_to_builder(*builder, ",\n        % = (data: *void, ed: *Ed.Editor, input: Ed.Tool_Input) { %(cast(*%) data, ed, input); }", header.name, header.name, name);
                }
            }

            if !found compiler_report(plugin.file, plugin.line, 1, tprint("tool % needs at least one of hover, press, drag, release or draw", name));

            append(*builder, " });\n");
        } else {
            wrong := false;

            for member: seen.procedures {
                header := member.header;
                if header.name != "draw" || !is_member_of(header, plugin.info) continue;

                found = true;

                if !has_plugin_shape(header, "Pane", .[Pointer_Of_Struct, Ed_Editor], false) wrong = true;
            }

            if wrong continue;

            if !found {
                compiler_report(plugin.file, plugin.line, 1, tprint("pane % needs a draw procedure: draw :: (pane: *%, ed: *Ed.Editor)", name, name));
                continue;
            }

            print_to_builder(*builder, "    Ed.register_pane(ed, .{ id = \"%\", title = \"%\", type = %, draw = (data: *void, ed: *Ed.Editor) { draw(cast(*%) data, ed); }, file = \"%\", line = % });\n",
                escaped(id), escaped(title), name, name, escaped(file), plugin.line);
        }
    }

    append(*builder, "}\n");

    return builder_to_string(*builder);
}

#scope_file

Command_Note :: struct {
    label: string; @Positional @Example("Scatter rocks")
} @Note("Command")

Shortcut_Note :: struct {
    key: string; @Positional @Required @Example("Ctrl+Shift+S")
} @Note("Shortcut")

Pane_Note :: struct {
    title: string; @Positional @Example("Stats")
} @Note("Pane")

Tool_Note :: struct {
    title: string; @Positional @Example("Scatter")
} @Note("Tool")

Ed_Editor :: "*Editor";

Pointer_Of_Struct :: "*"; // the first argument of a pane or tool procedure: checked by `is_member_of`

// Whether a node is declared in a file under `<project>/editor/` of the main program.
in_editor_folder :: (node: *Code_Node, project: string) -> bool {
    if !from_main_program(node) return false;

    return begins_with(node.enclosing_load.fully_pathed_filename, tprint("%/editor/", project));
}

// "scatter_selected" is "Scatter selected"; "Stats_Pane" is "Stats pane".
sentence_case :: (name: string) -> string {
    text := copy_string(name,, temp);

    for *text {
        if it.* == #char "_" it.* = #char " ";
        else if it_index == 0 && it.* >= #char "a" && it.* <= #char "z" it.* -= 32;
        else if it.* >= #char "A" && it.* <= #char "Z" it.* += 32;
    }

    return text;
}

// "Stats_Pane" is "stats_pane".
lower_case :: (name: string) -> string {
    return to_lower_copy(name,, temp);
}

// The label a `@Command` note names, or "".
command_label :: (header: *Code_Procedure_Header, note: string) -> string {
    command := Reflect.read_note(.[note], Command_Note,, temp);

    for problem: command.problems report_plugin(header, "Command", problem.message);

    return command.value.label;
}

// The key a command's `@Shortcut` note names, or "".
shortcut_of :: (entry: Plugin_Procedure) -> string {
    shortcut := Reflect.read_note(entry.notes, Shortcut_Note,, temp);

    for problem: shortcut.problems report_plugin(entry.header, "Shortcut", problem.message);

    return shortcut.value.key;
}

Hook_Note :: struct {
    name: string; // the editor's `Plugin_Hook` member
    entity: bool; // the procedure takes the entity
    path: bool; // the procedure takes the scene's path
}

// The hook a note names, if it is one.
hook_of :: (note: string) -> *Hook_Note {
    HOOKS :: Hook_Note.[
        .{ "SELECTION_CHANGED", false, false },
        .{ "SCENE_OPENED", false, true },
        .{ "SCENE_SAVED", false, true },
        .{ "BEFORE_PLAY", false, false },
        .{ "AFTER_PLAY", false, false },
        .{ "ENTITY_CREATED", true, false },
        .{ "ENTITY_DESTROYED", true, false },
    ];

    NOTES :: string.["OnSelectionChanged", "OnSceneOpened", "OnSceneSaved", "BeforePlay", "AfterPlay", "OnEntityCreated", "OnEntityDestroyed"];

    for NOTES if note_is(note, it) return *HOOKS[it_index];

    return null;
}

// Whether `header` is a procedure of a pane or tool struct: its first argument points to it.
is_member_of :: (header: *Code_Procedure_Header, info: *Type_Info_Struct) -> bool {
    if !header.arguments.count return false;

    first := header.arguments[0].type;
    if !first || first.type != .POINTER return false;

    return (cast(*Type_Info_Pointer) first).pointer_to == info;
}

// Reports a plugin procedure's mistake at the procedure's own line.
report_plugin :: (header: *Code_Procedure_Header, what: string, message: string) {
    compiler_report(header.enclosing_load.fully_pathed_filename, header.l0, header.c0, tprint("% is noted @%, so %", header.name, what, message));
}

// A type as the plugin shapes write it: "*Editor", "Entity", "string", "bool".
type_text :: (info: *Type_Info) -> string {
    if !info return "?";

    if info.type == {
        case .POINTER;
            return tprint("*%", type_text((cast(*Type_Info_Pointer) info).pointer_to));
        case .STRUCT;
            return (cast(*Type_Info_Struct) info).name;
        case .STRING;
            return "string";
        case .BOOL;
            return "bool";
        case .FLOAT;
            return "float";
        case .INTEGER;
            return "integer";
        case;
            return "?";
    }
}

// Whether a procedure's arguments have the types a plugin entry needs (`""` accepts a struct passed by value and `"*"`
// a pointer to a struct, for the entry's own type); reports it at the procedure's own line when not.
has_plugin_shape :: (header: *Code_Procedure_Header, note: string, wanted: [] string, returns_bool: bool) -> bool {
    good := header.arguments.count == wanted.count;

    if good {
        returns := header.returns.count;
        good = ifx returns_bool then (returns == 1 && header.returns[0].type && header.returns[0].type.type == .BOOL) else returns == 0;
    }

    if good {
        for wanted {
            got := header.arguments[it_index].type;

            if it == "" {
                good = got && got.type == .STRUCT;
            } else if it == "*" {
                good = got && got.type == .POINTER && (cast(*Type_Info_Pointer) got).pointer_to.type == .STRUCT;
            } else {
                good = type_text(got) == it;
            }

            if !good break;
        }
    }

    if good return true;

    text := "";

    for wanted {
        if it_index text = tprint("%, ", text);
        text = tprint("%%", text, ifx it == "" then "value: Component" else ifx it == "*" then "self: *T" else it);
    }

    report_plugin(header, note, tprint("must be (%)%", text, ifx returns_bool then " -> bool" else ", returning nothing"));

    return false;
}
