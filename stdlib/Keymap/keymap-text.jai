// Reads bindings from a file into the set.
//
// The text starts with a `[1]` version line. Each line is `[S-][C-][A-]key action`, where `key` is a character or a name such as `Space`, `Enter`, `F5` or `ArrowUp`. `action` is the name of a procedure registered with
// `add_proc`, or `:` followed by a command string passed to `command_string_proc`. A `N-` prefix flips whether the binding respects the keymap's `ignore_modifier_keys`. `#` starts a comment, and
// `[name]` selects the keymap the following lines go to.
// Returns false when
// the file cannot be read or has an invalid line. With `optional`, a missing file is not an error.
//
// ```jai,no_run
// map: Keymap;
// add_proc(*map, "jump", () {
//     /* ... */
// });
// load_from_file(*map, "keys", "keys.txt", optional = true);
// array_free(map.procs);
// ```
// Sources: [@dbechrd/jai-simpler, module.jai:161]
load_from_file :: (set: *Keymap_Set, short_name: string, filename: string, optional := false) -> bool {
    handler: Text_File_Handler;
    TH.start_file(*handler, short_name, filename, optional);
    defer TH.deinit(*handler);
    return load_from_handler(set, null, *handler);
}

// Reads bindings from a file into one keymap, ignoring `[section]` lines.
// Sources: [@dbechrd/jai-simpler, module.jai:161]
load_from_file :: (using keymap: *Keymap, short_name: string, full_path: string, optional := false) -> bool {
    handler: Text_File_Handler;
    TH.start_file(*handler, short_name, full_path, optional);
    defer TH.deinit(*handler);
    return load_from_handler(null, keymap, *handler);
}

#scope_module
// Parses bindings from an open `Text_File_Handler`. The `load_from_` procedures call it.
load_from_handler :: (set: *Keymap_Set, keymap: *Keymap, handler: *Text_File_Handler) -> bool {
    if handler.failed return false;

    current := keymap;
    if set && !current current = set.default_keymap;

    success := true;

    while true {
        line, found := TH.consume_next_line(handler);
        if !found break;

        if line.count >= 2 && line[0] == #char "[" && line[line.count - 1] == #char "]" {
            current = null;

            if set {
                section: string = .{ line.count - 2, line.data + 1 };
                for map: set.keymaps if map.section_name == section {
                    current = map;
                    break;
                }
            }

            if !current {
                TH.error(handler.*, "unknown or unexpected keymap section");
                success = false;
            }

            continue;
        }

        if !current {
            TH.error(handler.*, "binding has no selected keymap");
            success = false;
            continue;
        }

        chord, action := TH.break_by_spaces(line);
        flags: Event.Modifier_Flags;
        respect := true;
        valid := true;

        while chord.count >= 2 && chord[1] == #char "-" {
            prefix := chord[0];
            if prefix == #char "S" flags.shift_pressed = true;
            else if prefix == #char "C" flags.ctrl_pressed = true;
            else if prefix == #char "A" flags.alt_pressed = true;
            else if prefix == #char "N" respect = !respect;
            else {
                valid = false;
                break;
            }

            chord = .{ chord.count - 2, chord.data + 2 };
        }

        known, key := Names.key_for_name(chord);
        if !valid || !known || action.count == 0 {
            TH.error(handler.*, "invalid key binding");
            success = false;
            continue;
        }

        is_proc := action[0] != #char ":";
        if !is_proc action = .{ action.count - 1, action.data + 1 };

        added, reason := bind_chord(current, key, flags, respect, action, is_proc);
        if !added {
            TH.error(handler.*, "invalid binding action or modifiers (%)", reason);
            success = false;
        }
    }

    return success && !handler.failed;
}
#scope_export

// Writes the bindings of every keymap in the set in the format `load_from_file` reads.
//
// ```jai
// set: Keymap_Set;
// builder: String_Builder;
// print_to_builder(*builder, *set);
// text := builder_to_string(*builder);
// assert(text == "[1]\n");
// free(text);
// ```
// Sources: [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 0:34:34], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 1:52:16], [@jblow-stream-2021-07-21-discussion-about-notes, 0:35:44]
print_to_builder :: (builder: *String_Builder, set: *Keymap_Set) {
    append(builder, "[1]\n");

    for map: set.keymaps {
        append(builder, "[");
        append(builder, map.section_name);
        append(builder, "]\n");
        print_keymap_mappings_to_builder(builder, map);
    }
}

// Writes the bindings of one keymap in the format `load_from_file` reads.
// Sources: [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 0:34:34], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 1:52:16], [@jblow-stream-2021-07-21-discussion-about-notes, 0:35:44]
print_to_builder :: (builder: *String_Builder, keymap: *Keymap) {
    append(builder, "[1]\n");
    print_keymap_mappings_to_builder(builder, keymap);
}

#scope_module
// Writes only the binding lines of a keymap, without its `[section]` header.
print_keymap_mappings_to_builder :: (builder: *String_Builder, keymap: *Keymap) {
    for mapping: keymap.mappings {
        assert(!mapping.modifier_flags.cmd_meta_pressed, "keymap persistence grammar has no Meta modifier prefix");
        if mapping.modifier_flags.shift_pressed append(builder, "S-");
        if mapping.modifier_flags.ctrl_pressed append(builder, "C-");
        if mapping.modifier_flags.alt_pressed append(builder, "A-");
        if !mapping.respect_ignore_modifier_keys append(builder, "N-");

        name, owned := Names.name_for_key(cast(Key_Code) mapping.utf32);

        append(builder, name);
        if owned free(name);

        append(builder, " ");

        if mapping.proc_index < 0 {
            append(builder, ":");
            append(builder, mapping.command_string);
        } else append(builder, keymap.procs[mapping.proc_index].name);

        append(builder, "\n");
    }
}
