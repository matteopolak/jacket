#scope_module

// The conventions through which C headers say that an integer type takes named values, found from the headers alone
// when `infer_integer_enums` is set. Each yields an entry of `Typedef_Macro_Enum`, written as an enum in place of the
// integer typedef (`gr_write_typedef_enum`):
//
// 1. A C enum whose enumerators the headers also name through macros (`#define CLOCK_MONOTONIC _CLOCK_MONOTONIC`):
//    each such macro names its enumerator (`gr_enum_restating_macros`).
// 2. A run of integer macros that follows an integer typedef at once, in the same header, under one prefix whose last
//    word the typedef's name holds (`typedef Uint32 SDL_InitFlags;` then `#define SDL_INIT_VIDEO ...`).
// 3. Macros under the prefix that the typedef's name stands for: `_t` and a trailing `id` or `Flags` are dropped and the
//    words are written in capitals (`clockid_t` is `CLOCK_`, `SDL_WindowFlags` is `SDL_WINDOW_`). A prefix that
//    several typedefs stand for belongs to none of them, except that `<x>id_t` takes it from `<x>_t` (`clockid_t`
//    over `clock_t`: the first names a kind of clock, the second counts ticks).
// 4. A typedef `XFlags` of an integer next to a C enum `XFlagBits`: the typedef is the enum, as `enum_flags`.
// 5. A member named for the first letter of its record and a word (`d_type` of `dirent`) has the values under the
//    initials (`DT_*`), with no typedef (`gr_infer_member_enums`).
//
// A group needs at least three macros whose values are integers that fit the type. Every macro also stays a constant
// under its C name, so existing code compiles. A group the headers do not place, because several typedefs claim it or
// because it follows a typedef whose name does not mention it, is reported and left as constants.

// The macros and typedefs that entries have already taken.
Convention_Claims :: GR_Table.Table(*Declaration, bool);

// A declaration and where its header has it.
Convention_Position :: struct {
    file: u64;
    line: u32;
    column: u32;
    declaration: *Declaration;
}

gr_compare_positions :: (a: Convention_Position, b: Convention_Position) -> s64 {
    if a.file != b.file return ifx a.file < b.file then -1 else 1;
    if a.line != b.line return ifx a.line < b.line then -1 else 1;
    if a.column != b.column return ifx a.column < b.column then -1 else 1;

    return 0;
}

// A typedef that convention 3 considers, and the prefix its name stands for.
Convention_Typedef :: struct {
    typedef: *Declaration;
    type: *CType;
    prefix: string;
    // Spelled `<x>id_t`: the name says the values are identifiers.
    identifier: bool;
}

// The name of the C enum that holds the bits of the flags typedef `name`, and whether `name` is such a typedef. The name
// ends in `Flags`, followed by an optional suffix of capitals and digits: `VkQueueFlags` has `VkQueueFlagBits`, and
// `VkDebugUtilsMessageSeverityFlagsEXT` has `VkDebugUtilsMessageSeverityFlagBitsEXT`.
gr_flag_bits_name :: (name: string) -> string, bool {
    suffix := name.count;

    for < name {
        if (it >= #char "A" && it <= #char "Z") || (it >= #char "0" && it <= #char "9") suffix = it_index;
        else break;
    }

    stem := GR_String.slice(name, 0, suffix);
    if stem.count <= 5 || !GR_String.ends_with(stem, "Flags") return "", false;

    return tprint("%FlagBits%", GR_String.slice(stem, 0, stem.count - 5), GR_String.slice(name, suffix, name.count - suffix)), true;
}

// Adds to `entries` what the conventions of `infer_integer_enums` find, after the entries that
// `typedef_enums_from_macros` wrote there. Typedefs and macros that an entry has are left to it.
gr_infer_integer_enums :: (generator: *Generator, options: *Generate_Bindings_Options, known: *GR_Table.Table(string, *Declaration), groups: [..] Inferred_Macro_Group, restating: *Convention_Claims, entries: *[..] Typedef_Macro_Enum) {
    if !options.infer_integer_enums || options.c_enum_emulation return;

    claims: Convention_Claims;
    owned: [..] string;
    first_new := entries.count;

    defer GR_Table.deinit(*claims);

    defer {
        for owned free(it);
        array_free(owned);
    }

    for entry: entries.* {
        if entry.typedef GR_Table.table_set(*claims, entry.typedef, true);
        for entry.members GR_Table.table_set(*claims, it, true);
    }

    members := generator.global_scope.members;

    // Convention 4 first, as the header names the pairing outright: `XFlags` and `XFlagBits`.
    for typedef: members {
        type := gr_convention_type(typedef, *claims);
        if !type continue;

        bits_name, named := gr_flag_bits_name(typedef.name);
        if !named continue;

        bits: *Enum;

        for declaration: members if declaration.kind == .ENUM && declaration.name == bits_name bits = cast(*Enum) declaration;

        if !bits || !bits.enumerates.count || !bits.type || bits.type.size != type.size continue;

        entry: Typedef_Macro_Enum;
        entry.typedef = typedef;
        entry.bits = bits;

        GR_Table.table_set(*claims, typedef, true);
        array_add(entries, entry);
    }

    // Convention 2: the macros that follow a typedef. The members are not in source order, so each is placed by its
    // position in its file.
    ordered: [..] Convention_Position;

    defer array_free(ordered);

    for member: members if member.location.file array_add(*ordered, Convention_Position.{ file = cast(u64) member.location.file, line = member.location.line, column = member.location.column, declaration = member });

    GR_Sort.quick_sort(ordered, gr_compare_positions);

    for position, index: ordered {
        typedef := position.declaration;
        type := gr_convention_type(typedef, *claims);

        if !type continue;

        run: [..] *Declaration;

        defer array_free(run);

        next := index + 1;

        while next < ordered.count && ordered[next].file == position.file && ordered[next].declaration.kind == .MACRO_DEFINITION {
            array_add(*run, ordered[next].declaration);
            next += 1;
        }

        prefix := gr_run_prefix(run);
        if !prefix.count continue;

        entry, repeated := gr_prefixed_entry(typedef, type, prefix, run, known, groups, restating, *claims);

        if !entry.members.count {
            if repeated && options.log_unplaced_enums && gr_name_mentions(typedef.name, prefix) log("Bindings_Generator: note: macros of `%*` follow `%` but some share a value; they stay constants\n", prefix, typedef.name);

            gr_free_typedef_macro_enum(entry);
            continue;
        }

        if !gr_name_mentions(typedef.name, prefix) {
            if options.log_unplaced_enums log("Bindings_Generator: note: % macros of `%*` follow `%` but its name does not mention them; they stay constants\n", entry.members.count, prefix, typedef.name);

            gr_free_typedef_macro_enum(entry);
            continue;
        }

        gr_claim_entry(entry, *claims);
        array_add(entries, entry);
    }

    // Convention 3: the prefix a typedef's name stands for.
    candidates: [..] Convention_Typedef;

    defer array_free(candidates);

    for typedef: members {
        type := gr_convention_type(typedef, *claims);
        if !type continue;

        prefix, identifier, ok := gr_name_prefix(typedef.name, *owned);
        if ok array_add(*candidates, Convention_Typedef.{ typedef = typedef, type = type, prefix = prefix, identifier = identifier });
    }

    for candidate, index: candidates {
        // Each prefix is handled once, with its first typedef.
        first := true;
        for 0..index - 1 if candidates[it].prefix == candidate.prefix first = false;
        if !first continue;

        winner := candidate;
        count := 0;
        identifiers := 0;

        for other: candidates if other.prefix == candidate.prefix {
            count += 1;

            if other.identifier {
                identifiers += 1;
                winner = other;
            }
        }

        entry, repeated := gr_prefixed_entry(winner.typedef, winner.type, winner.prefix, members, known, groups, restating, *claims);

        if repeated && options.log_unplaced_enums log("Bindings_Generator: note: macros of `%*` could be the values of `%` but some share a value; they stay constants\n", winner.prefix, winner.typedef.name);

        if entry.members.count && count > 1 && identifiers != 1 {
            if options.log_unplaced_enums {
                names: [..] string;

                defer array_free(names);

                for other: candidates if other.prefix == candidate.prefix array_add(*names, tprint("`%`", other.typedef.name));

                joined := GR_String.join(..names, separator = ", ");

                defer free(joined);

                log("Bindings_Generator: note: % macros of `%*` could be the values of %; they stay constants\n", entry.members.count, candidate.prefix, joined);
            }

            gr_free_typedef_macro_enum(entry);
            continue;
        }

        if !entry.members.count {
            gr_free_typedef_macro_enum(entry);
            continue;
        }

        gr_claim_entry(entry, *claims);
        array_add(entries, entry);
    }

    // The declarations are not in a fixed order, so the entries are written by typedef name.
    added: [] Typedef_Macro_Enum = .{ count = entries.count - first_new, data = entries.data + first_new };

    GR_Sort.quick_sort(added, (a: Typedef_Macro_Enum, b: Typedef_Macro_Enum) -> s64 {
        return GR_String.compare(a.typedef.name, b.typedef.name);
    });

    // Convention 5: members named for their record.
    gr_infer_member_enums(generator, options, known, groups, restating, *claims, *owned, entries);
}

// The integer type of `typedef` when the conventions may turn it into an enum: a plain integer typedef whose name is
// the header's own and that no entry has yet. Null for anything else.
gr_convention_type :: (typedef: *Declaration, claims: *Convention_Claims) -> *CType {
    if !typedef || typedef.kind != .TYPEDEF || !typedef.name.count || typedef.name[0] == #char "_" return null;

    found, _ := GR_Table.table_find(claims, typedef);
    if found return null;

    // An integer that is a size, an offset or a handle is not one of a set of values.
    chain := typedef.type;

    while chain && chain.type_of_typedef {
        if gr_address_sized_name(chain.type_of_typedef.name) return null;

        chain = chain.type_of_typedef.type;
    }

    type := gm_underlying(typedef.type);
    if !type || type.pointer_to || type.type_of_enum || type.type_of_struct || type.array_element_type || type.type_of_function return null;
    if type.flags & .BOOL || type.number_flags & .FLOAT || type.number_flags & .CHAR return null;
    if !(type.number_flags & ._8BIT) && !(type.number_flags & ._16BIT) && !(type.number_flags & ._32BIT) && !(type.number_flags & ._64BIT) return null;

    return type;
}

// Whether `name` is of a type that holds the size of an object, a difference of addresses or an address: `size_t`,
// `ptrdiff_t`, `intptr_t` and the types that name them (`GLintptr`).
gr_address_sized_name :: (name: string) -> bool {
    return GR_String.contains_nocase(name, "ptr") || GR_String.ends_with(name, "size_t");
}

gr_claim_entry :: (entry: Typedef_Macro_Enum, claims: *Convention_Claims) {
    if entry.typedef GR_Table.table_set(claims, entry.typedef, true);
    for entry.members GR_Table.table_set(claims, it, true);
}

// The entry of `typedef` for the macros among `source` under `prefix` that no entry has, that no inferred group has, that
// do not only name an enumerator (`restating`),
// and whose values are integers that fit `type`. With fewer than three, it has no members. Named values differ: when two
// macros have the same value (configuration switches, counts, aliases of a maximum) the entry has no members and the
// second result is true.
gr_prefixed_entry :: (typedef: *Declaration, type: *CType, prefix: string, source: [] *Declaration, known: *GR_Table.Table(string, *Declaration), groups: [..] Inferred_Macro_Group, restating: *Convention_Claims, claims: *Convention_Claims) -> Typedef_Macro_Enum, bool {
    entry: Typedef_Macro_Enum;
    entry.typedef = typedef;

    for declaration: source {
        if declaration.kind != .MACRO_DEFINITION || declaration.macro_value_result != .KEEP continue;
        if !GR_String.begins_with(declaration.name, prefix) || declaration.name.count == prefix.count continue;

        found, _ := GR_Table.table_find(claims, declaration);
        restated, _ := GR_Table.table_find(restating, declaration);

        if found || restated || gr_group_of_macro(groups, declaration) continue;

        value, ok := gr_macro_integer(declaration, known, 0);
        if !ok || !gr_value_fits(value, type) continue;

        array_add(*entry.members, declaration);
        array_add(*entry.values, value);
    }

    repeated := false;

    for first: 0..entry.values.count - 1 {
        for second: 0..first - 1 if entry.values[first] == entry.values[second] repeated = true;
    }

    if entry.members.count < 3 repeated = false;

    if entry.members.count < 3 || repeated {
        array_reset(*entry.members);
        array_reset(*entry.values);
    }

    return entry, repeated;
}

// The prefix, ending in `_`, that the first three macros of `run` share, when the macros up to the first one without
// it are at least three and the prefix is at least three letters. Empty otherwise.
gr_run_prefix :: (run: [] *Declaration) -> string {
    if run.count < 3 return "";

    first := run[0].name;
    length := 0;

    while length < first.count && length < run[1].name.count && length < run[2].name.count && first[length] == run[1].name[length] && first[length] == run[2].name[length] length += 1;

    // Back up to the last `_` that they share.
    while length > 0 && first[length - 1] != #char "_" length -= 1;
    if length < 3 return "";

    // One library word (`EGL_`) is no kind of value.
    prefix := GR_String.slice(first, 0, length);
    if !GR_String.contains(GR_String.slice(prefix, 0, prefix.count - 1), #char "_") return "";

    return prefix;
}

// Whether the last word of `prefix` (`INIT` of `SDL_INIT_`) is one of the words of `name`, in any letter case.
gr_name_mentions :: (name: string, prefix: string) -> bool {
    body := GR_String.slice(prefix, 0, prefix.count - 1);
    last := body;
    split, _, tail := GR_String.split_from_right(body, #char "_");

    if split last = tail;

    words := gr_name_words(name);

    defer array_free(words);

    for words if GR_String.equal_nocase(it, last) return true;

    return false;
}

gr_is_upper :: (c: u8) -> bool {
    return c >= #char "A" && c <= #char "Z";
}

gr_is_lower :: (c: u8) -> bool {
    return c >= #char "a" && c <= #char "z";
}

// The words of a C name: it is split at `_` and where a capital follows a small letter or starts a word after
// capitals (`SDL_WindowFlags` is `SDL`, `Window`, `Flags`). The words point into `name`.
gr_name_words :: (name: string) -> [..] string {
    words: [..] string;

    if !name.count return words;

    start := 0;

    for index: 0..name.count - 1 {
        c := name[index];

        if c == #char "_" {
            if index > start array_add(*words, GR_String.slice(name, start, index - start));
            start = index + 1;
            continue;
        }

        if index > start && gr_is_upper(c) {
            previous := name[index - 1];
            next_is_lower := index + 1 < name.count && gr_is_lower(name[index + 1]);

            if gr_is_lower(previous) || (gr_is_upper(previous) && next_is_lower) {
                array_add(*words, GR_String.slice(name, start, index - start));
                start = index;
            }
        }
    }

    if name.count > start array_add(*words, GR_String.slice(name, start, name.count - start));

    return words;
}

// The macro prefix that the typedef name `name` stands for, whether it was spelled with `id`, and whether it stands for
// one. A name stands for the values of a kind only when it says so: `Flags` or `_t` after `id` ends it
// (`SDL_WindowFlags` is `SDL_WINDOW_`, `clockid_t` is `CLOCK_`). A plain `time_t` or `pthread_t` names a thing, so
// the macros under `TIME_` and `PTHREAD_` are not its values, and neither are those under a single library word
// (`VkFlags` and `VK_`), except for `id`. `id` ends a longer word only when three letters stay (`pid_t` has no
// prefix). The prefix is in capitals and is added to `owned`.
gr_name_prefix :: (name: string, owned: *[..] string) -> string, bool, bool {
    words := gr_name_words(name);

    defer array_free(words);

    identifier := false;
    kind := false;

    if words.count > 1 && GR_String.equal_nocase(words[words.count - 1], "t") {
        last := words[words.count - 2];

        if last.count >= 5 && gr_is_lower(last[last.count - 1]) && GR_String.equal(GR_String.slice(last, last.count - 2, 2), "id") {
            words.count -= 1;
            words[words.count - 1] = GR_String.slice(last, 0, last.count - 2);
            identifier = true;
            kind = true;
        }
    } else if words.count > 1 && (GR_String.equal_nocase(words[words.count - 1], "flags") || GR_String.equal_nocase(words[words.count - 1], "flag")) {
        words.count -= 1;
        kind = true;
    }

    if !kind || !words.count || (words.count < 2 && !identifier) return "", false, false;

    builder: String_Builder;

    defer free_buffers(*builder);

    for word: words {
        for word append(*builder, to_upper(it));
        append(*builder, "_");
    }

    prefix := builder_to_string(*builder);

    array_add(owned, prefix);

    return prefix, identifier, true;
}

// The macros that only name an enumerator, and with `infer_integer_enums` the alias each gives it: `#define
// CLOCK_MONOTONIC _CLOCK_MONOTONIC` names `_CLOCK_MONOTONIC` of `clockid_t` as `CLOCK_MONOTONIC`, the name without its
// leading underscores. A macro that restates an enumerator (`#define SOCK_STREAM SOCK_STREAM`) is that enumerator, so
// no group of values collects it. Call it before the macros are evaluated, when their tokens can still be read; the
// table is the caller's to free.
gr_enum_restating_macros :: (generator: *Generator, owner: *Generator_Session.Session, options: *Generate_Bindings_Options) -> Convention_Claims {
    restating: Convention_Claims;

    if !options.infer_integer_enums && !options.infer_macro_enums.count return restating;

    enumerators: GR_Table.Table(string, *Declaration);

    defer GR_Table.deinit(*enumerators);

    for declaration: generator.global_scope.members {
        enumeration: *Enum;

        if declaration.kind == .ENUM {
            enumeration = cast(*Enum) declaration;
        } else if declaration.kind == .TYPEDEF {
            // `typedef enum { ... } name;` has no enum of its own in the scope.
            type := gm_underlying(declaration.type);
            if type enumeration = type.type_of_enum;
        }

        if !enumeration continue;

        for value: enumeration.enumerates if value && value.name.count GR_Table.table_set(*enumerators, value.name, value);
    }

    aliases := options.infer_integer_enums && !options.c_enum_emulation;

    for declaration: generator.global_scope.members {
        if declaration.kind != .MACRO_DEFINITION || !declaration.expression || declaration.expression.kind != .LITERAL continue;

        literal := cast(*Literal) declaration.expression;
        if literal.literal_kind != .MACRO || literal.macro_value.tokens.count != 1 continue;

        body := raw_string_from_macro_tokens(literal.macro_value);

        defer free(body);

        found, value := GR_Table.table_find(*enumerators, body);
        if !found || !value continue;

        GR_Table.table_set(*restating, declaration, true);

        name := body;
        for 1..name.count if name.count > 1 && name[0] == #char "_" name = GR_String.slice(name, 1, name.count - 1);

        if aliases && name == declaration.name && name != body Generator_Session.append_owned(owner, *generator.enum_value_aliases, Enum_Value_Alias.{ value = value, name = declaration.name });
    }

    return restating;
}
