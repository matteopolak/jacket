// The target for a mapping-string name such as `leftx` or `dpup`, or `.UNINITIALIZED` for an unknown name.
//
// ```jai
// assert(input_name_to_input_target("start") == .START);
// assert(input_name_to_input_target("nope") == .UNINITIALIZED);
// ```
// Sources: [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 4:30:55]
input_name_to_input_target :: (name: string) -> SDL_Input_Target {
    for candidate, index: input_names {
        if name == candidate return cast(SDL_Input_Target) (index + 1);
    }

    return .UNINITIALIZED;
}

// Builds the 32-character SDL GUID for a device from its bus type, vendor, product and version. The
// string lives in temporary storage.
//
// ```jai
// guid := get_guid_string(3, 0x45e, 0x28e, 0x110);
// assert(guid.count == 32);
// ```
// Sources: [@jblow-stream-2025-03-26-you-are-educated-stupid-cannot-understand, 0:00:50], [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 4:30:36], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 0:29:57]
get_guid_string :: (bustype: s16, vendor: s16, product: s16, version: s16) -> temp_string: string {
    result := talloc_string(32);
    for i: 0..31 result[i] = #char "0";

    values := u16.[cast,trunc(u16) bustype, cast,trunc(u16) vendor, cast,trunc(u16) product, cast,trunc(u16) version];
    for value, i: values {
        offset := i * 8;
        result[offset] = hex_digits[(value >> 4) & 15];
        result[offset + 1] = hex_digits[value & 15];
        result[offset + 2] = hex_digits[(value >> 12) & 15];
        result[offset + 3] = hex_digits[(value >> 8) & 15];
    }

    return result;
}

// Parses one SDL mapping line. Returns the mapping and whether the line was valid. Fields for inputs that have no
// [SDL_Input_Target] (the `misc` and `paddle` buttons, `touchpad`) and the `crc`, `hint`, `sdk`, `type` and `face`
// qualifiers are skipped. An entry for half an axis (`+a2`, `-lefty`) or an inverted one (`a1~`) cannot be held and is
// left out of the mapping. The caller owns
// the result: free its `guid`, `name` and `platform` strings and its `mappings` array.
//
// ```jai
// mapping, ok := parse_gamepad_mapping_string("guid,Pad,a:b0,righttrigger:a5");
// assert(ok && mapping.mappings[1].type == .AXIS && mapping.mappings[1].index == 5);
//
// _, ok = parse_gamepad_mapping_string("guid,Pad,bogus:b0");
// assert(!ok);
// ```
// Sources: [@jblow-stream-2025-03-26-you-are-educated-stupid-cannot-understand, 0:11:13], [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 4:30:40], [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 4:31:23]
parse_gamepad_mapping_string :: (input: string) -> map: SDL_Gamepad_Mapping, success: bool {
    result: SDL_Gamepad_Mapping;
    committed := false;

    defer if !committed release_mapping(result);
    cursor: int = 0;
    guid, has_name := take_field(input, *cursor);

    if !has_name || guid.count == 0 return .{}, false;

    name, has_mappings := take_field(input, *cursor);
    if name.count == 0 || !has_mappings return .{}, false;

    result.guid = copy_string(guid);
    result.name = copy_string(name);

    while cursor < input.count {
        field, more := take_field(input, *cursor);
        if field.count == 0 {
            if more return .{}, false;
            break;
        }

        colon: int = 0;
        while colon < field.count && field[colon] != #char ":" colon += 1;
        if colon == field.count || colon == 0 || colon + 1 == field.count return .{}, false;

        target_name := slice(field, 0, colon);
        source := slice(field, colon + 1, field.count);

        if target_name == "platform" {
            free(result.platform);
            result.platform = copy_string(source);
            continue;
        }

        if is_skipped_field(target_name) continue;

        // `+` or `-` picks half of an axis and `~` turns one round. Such an entry is checked like any other, then left out.
        held := true;

        if target_name.count > 0 && (target_name[0] == #char "+" || target_name[0] == #char "-") {
            target_name = slice(target_name, 1, target_name.count);
            held = false;
        }

        if source[0] == #char "+" || source[0] == #char "-" {
            source = slice(source, 1, source.count);
            held = false;
        }

        if source.count > 1 && source[source.count - 1] == #char "~" {
            source = slice(source, 0, source.count - 1);
            held = false;
        }

        if source.count == 0 return .{}, false;

        entry: SDL_Input_Map;
        entry.target = input_name_to_input_target(target_name);
        if entry.target == .UNINITIALIZED return .{}, false;

        number_start: int = 1;

        if source[0] == #char "a" entry.type = .AXIS;
        else if source[0] == #char "b" entry.type = .BUTTON;
        else if source[0] == #char "h" entry.type = .HAT;
        else return .{}, false;

        if entry.type == .HAT {
            dot := number_start;
            while dot < source.count && source[dot] != #char "." dot += 1;
            if dot == source.count return .{}, false;

            ok, value := parse_index(slice(source, number_start, dot));
            if !ok return .{}, false;

            entry.index = value;
            ok, value = parse_index(slice(source, dot + 1, source.count));
            if !ok || value == 0 || value > 15 return .{}, false;

            entry.subindex = value;
        } else {
            ok, value := parse_index(slice(source, number_start, source.count));
            if !ok return .{}, false;
            entry.index = value;
        }

        if held array_add(*result.mappings, entry);
    }

    committed = true;

    return result, true;
}

#scope_module
// Frees the strings and the entry list of a mapping.
release_mapping :: (map: SDL_Gamepad_Mapping) {
    free(map.guid);
    free(map.name);
    free(map.platform);
    array_free(map.mappings);
}

input_names := string.[
    "leftx", "rightx", "lefty", "righty", "lefttrigger", "righttrigger",
    "dpleft", "dpright", "dpup", "dpdown", "back", "guide", "start",
    "leftshoulder", "rightshoulder", "leftstick", "rightstick", "a", "b", "x", "y"
];

// Names the SDL database uses that have nothing to set in an `SDL_Gamepad_Mapping`.
skipped_names := string.[
    "misc1", "misc2", "misc3", "misc4", "misc5", "misc6", "paddle1", "paddle2", "paddle3", "paddle4", "touchpad",
    "crc", "hint", "sdk>=", "sdk<=", "type", "face"
];

is_skipped_field :: (name: string) -> bool {
    for skipped_names if it == name return true;
    return false;
}

hex_digits :: "0123456789abcdef";

slice :: (s: string, begin: int, end: int) -> string {
    return .{ end - begin, s.data + begin };
}

take_field :: (input: string, cursor: *int) -> string, bool {
    begin := cursor.*;

    while cursor.* < input.count && input[cursor.*] != #char "," cursor.* += 1;

    result := slice(input, begin, cursor.*);
    more := cursor.* < input.count;

    if more cursor.* += 1;

    return result, more;
}

parse_index :: (s: string) -> bool, s32 {
    if s.count == 0 return false, 0;

    result: s32 = 0;

    for c: s {
        if c < #char "0" || c > #char "9" return false, 0;
        digit := cast(s32) c - #char "0";
        if result > (0x7fffffff - digit) / 10 return false, 0;
        result = result * 10 + digit;
    }

    return true, result;
}
