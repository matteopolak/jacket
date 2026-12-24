// Clears the bindings of one keymap and frees them. Keeps the registered procedures.
// Sources: [@jblow-stream-2024-10-06-vr-christian-stream, 0:37:44], [@jblow-stream-2021-07-21-discussion-about-notes, 0:36:05], [@jblow-stream-2020-07-23-programming-compiler-module-code-documenting, 0:30:27]
reset_keymap :: (keymap: *Keymap) {
    for mapping: keymap.mappings if mapping.proc_index < 0 free(mapping.command_string);
    array_reset(*keymap.mappings);
}

// Registers a procedure under `name` so bindings can refer to it. Pass a plain procedure for a press,
// or one that takes a `bool` for a key that is held.
//
// ```jai
// map: Keymap;
// add_proc(*map, "jump", () {
//     /* ... */
// });
// add_proc(*map, "run", (down: bool) {
//     /* ... */
// });
// assert(map.procs.count == 2);
// array_free(map.procs);
// ```
// Sources: [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 0:43:36], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 1:52:36], [@dbechrd/jai-simpler, input.jai:16]
add_proc :: (keymap: *Keymap, name: string, proc: Key_Press_Proc) {
    info: Keymap.Proc_Info;
    info.name = name;
    info.press_proc = proc;
    array_add(*keymap.procs, info);
}

// Registers a procedure under `name` so bindings can refer to it. Pass a plain procedure for a press,
// or one that takes a `bool` for a key that is held.
// Sources: [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 0:43:36], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 1:52:36], [@dbechrd/jai-simpler, input.jai:16]
add_proc :: (keymap: *Keymap, name: string, proc: Key_Hold_Proc) {
    info: Keymap.Proc_Info;
    info.name = name;
    info.toggle_proc = proc;
    array_add(*keymap.procs, info);
}

#scope_module
// Binds `key` with the given modifiers to a registered procedure (`is_proc`) or a command string, replacing any binding of the same key and modifiers.
//
// Returns whether it worked and, if not, why. `respect_ignore_modifier_keys` false makes the binding ignore the keymap's `ignore_modifier_keys` setting.
bind_chord :: (keymap: *Keymap, key: Key_Code, modifier_flags: Event.Modifier_Flags, respect_ignore_modifier_keys: bool, command: string, is_proc: bool) -> (success: bool, error_type: Text.Refusal) {
    if (key == .SHIFT && modifier_flags.shift_pressed) || (key == .CTRL && modifier_flags.ctrl_pressed) || (key == .ALT && modifier_flags.alt_pressed) || (key == .CMD && modifier_flags.cmd_meta_pressed) return false, .NONSENSICAL_MODIFIERS;

    mapping: Single_Key_Mapping;
    mapping.utf32 = cast(u32) key;
    mapping.modifier_flags = modifier_flags;
    mapping.respect_ignore_modifier_keys = respect_ignore_modifier_keys;

    if is_proc {
        for info, index: keymap.procs if info.name == command {
            mapping.proc_index = cast(s32) index;
            break;
        }

        if mapping.proc_index < 0 return false, .UNKNOWN_COMMAND;
    } else mapping.command_string = copy_string(command);

    for *existing: keymap.mappings {
        if existing.utf32 == mapping.utf32 && existing.modifier_flags.packed == modifier_flags.packed {
            if existing.proc_index < 0 free(existing.command_string);
            existing.* = mapping;
            return true, .NO_ERROR;
        }
    }

    array_add(*keymap.mappings, mapping);

    return true, .NO_ERROR;
}

#scope_export

// Runs the binding that matches `event` in the first enabled keymap that has one. Returns true when
// one did, so the caller can skip its own handling. Only keyboard and mouse wheel events match.
// Sources: [@jblow-stream-2025-04-06-delivering-value-playtesters, 0:02:24], [@jblow-stream-2025-03-26-you-are-educated-stupid-cannot-understand, 1:07:33], [@jblow-stream-2022-03-13-ui-situation, 0:01:04]
handle_event :: (set: *Keymap_Set, event: Event) -> bool {
    for map: set.keymaps if map.enabled && keymap_handle_event(map.*, event) return true;
    return false;
}

// Like `handle_event`, but for a single keymap.
// Sources: [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 0:46:07], [@jblow-stream-2025-03-26-you-are-educated-stupid-cannot-understand, 1:07:33], [@jblow-stream-2022-03-14-ui-situation, 1:00:16]
keymap_handle_event :: (keymap: Keymap, e: Event) -> bool {
    if e.type != .KEYBOARD && e.type != .MOUSE_WHEEL return false;

    key := e.key_code;
    down := e.key_pressed != 0;

    if e.type == .MOUSE_WHEEL {
        if e.wheel_delta == 0 return false;
        key = .MOUSE_WHEEL_UP;
        if e.wheel_delta < 0 key = .MOUSE_WHEEL_DOWN;
        down = true;
    }

    // A modifier key's own flag is not one of the modifiers held with it.
    flags := e.modifier_flags;
    if key == .SHIFT flags.shift_pressed = false;
    if key == .CTRL flags.ctrl_pressed = false;
    if key == .ALT flags.alt_pressed = false;
    if key == .CMD flags.cmd_meta_pressed = false;

    if down {
        for *mapping: keymap.mappings {
            if mapping.utf32 != cast(u32) key || !mapping_modifiers_match(keymap, mapping.*, flags) continue;

            if mapping.proc_index >= 0 {
                info := keymap.procs[mapping.proc_index];
                if info.press_proc info.press_proc();
                else if info.toggle_proc && !mapping.toggled_on {
                    mapping.toggled_on = true;
                    info.toggle_proc(true);
                }
            } else {
                assert(keymap.command_string_proc != null, "a command binding requires command_string_proc");
                keymap.command_string_proc(mapping.command_string);
            }

            return true;
        }

        return false;
    }

    handled := false;

    for *mapping: keymap.mappings {
        if !mapping.toggled_on continue;

        // Releasing another key ends a hold only when that takes away a modifier the binding needs.
        lost_modifier := mapping_uses_modifiers(keymap, mapping.*) && (mapping.modifier_flags.packed & ~flags.packed) != 0;

        if mapping.utf32 == cast(u32) key || lost_modifier {
            mapping.toggled_on = false;
            assert(mapping.proc_index >= 0);
            proc := keymap.procs[mapping.proc_index].toggle_proc;

            assert(proc != null);
            proc(false);
            handled = true;
        }
    }

    return handled;
}

#scope_module
mapping_modifiers_match :: (keymap: Keymap, mapping: Single_Key_Mapping, flags: Event.Modifier_Flags) -> bool {
    return !mapping_uses_modifiers(keymap, mapping) || mapping.modifier_flags.packed == flags.packed;
}

mapping_uses_modifiers :: (keymap: Keymap, mapping: Single_Key_Mapping) -> bool {
    ignore := keymap.ignore_modifier_keys;
    if !mapping.respect_ignore_modifier_keys ignore = !ignore;
    return !ignore;
}
