#scope_module

// Related integer macros, found without any list of names. The macros of the headers that `infer_macro_enums`
// names are grouped by the part of the name up to and including its first `_`: `AI_PASSIVE` and `AI_CANONNAME`
// belong to `AI_`. A group of at least three macros whose values are all known is written as an enum, and as an
// `enum_flags` when at least three of its values are single bits and the rest are zero or combinations of bits.
Inferred_Macro_Group :: struct {
    prefix: string;
    members: [..] *Declaration;
    values: [..] s64;
}

// The group of each grouped macro, by macro name; the macros in `restating` are no group's. The collection is the caller's to free.
gr_infer_macro_groups :: (generator: *Generator, options: *Generate_Bindings_Options, restating: *Convention_Claims) -> [..] Inferred_Macro_Group {
    groups: [..] Inferred_Macro_Group;
    if !options.infer_macro_enums.count return groups;

    known: GR_Table.Table(string, *Declaration);

    defer GR_Table.deinit(*known);

    gr_known_macros(generator, *known);

    for declaration: generator.global_scope.members {
        if declaration.kind != .MACRO_DEFINITION || declaration.macro_value_result != .KEEP continue;
        if !gr_macro_from_listed_header(declaration, options) continue;

        found, _ := GR_Table.table_find(restating, declaration);
        if found continue;

        prefix := gr_macro_prefix(declaration.name);
        if !prefix.count continue;

        value, ok := gr_macro_integer(declaration, *known, 0);
        if !ok continue;

        group: *Inferred_Macro_Group;
        for *candidate: groups if candidate.prefix == prefix group = candidate;

        if !group {
            group = array_add(*groups);
            group.prefix = prefix;
        }

        array_add(*group.members, declaration);
        array_add(*group.values, value);
    }

    kept := 0;

    for group: groups {
        if group.members.count >= 3 {
            groups[kept] = group;
            kept += 1;
        } else {
            array_free(group.members);
            array_free(group.values);
        }
    }

    groups.count = kept;

    return groups;
}

// Fills `known` with the macros that keep a value, by name.
gr_known_macros :: (generator: *Generator, known: *GR_Table.Table(string, *Declaration)) {
    for declaration: generator.global_scope.members {
        if declaration.kind != .MACRO_DEFINITION continue;
        if declaration.macro_value_result == .NEEDS_CHECKING check_macro_value(declaration);
        if declaration.macro_value_result == .KEEP GR_Table.table_set(known, declaration.name, declaration);
    }
}

// An integer typedef that `typedef_enums_from_macros` writes as an enum, and the macros that are its members.
Typedef_Macro_Enum :: struct {
    typedef: *Declaration;
    // Set when the header already declares the typedef as a C enum: its members only keep their names.
    existing: *Enum;
    // For `existing`: the names the macros give its values, such as `CLOCK_MONOTONIC` for `_CLOCK_MONOTONIC`.
    aliases: [..] Enum_Value_Alias;
    members: [..] *Declaration;
    // The values of `members`, which say whether the enum is flags, and for a typedef the headers do not declare, its
    // integer type.
    values: [..] s64;
    // For a typedef the headers do not declare: the enum's name.
    name: string;
    // Set when the typedef names the bits of a C enum, as `VkQueueFlags` does for `VkQueueFlagBits`: the typedef is that
    // enum, written as flags.
    bits: *Enum;
    // For an enum of a record's members (`gr_infer_member_enums`): the integer type the enum has, and the members it
    // is the type of.
    type: *CType;
    users: [..] *Declaration;
}

// The typedefs named by the options' `typedef_enums_from_macros`, each with the macros of its header under its
// prefix whose values are integers that fit the typedef's type. A typedef that is not an integer type, or that has
// no such macro, is left as it is. A typedef the header declares as a C enum is listed with no members. With
// `infer_integer_enums`, the typedefs that the headers' conventions give values follow (`gr_infer_integer_enums`). The
// collection is the caller's to free with `gr_free_typedef_macro_enums`.
gr_typedef_macro_enums :: (generator: *Generator, options: *Generate_Bindings_Options, groups: [..] Inferred_Macro_Group, restating: *Convention_Claims) -> [..] Typedef_Macro_Enum {
    result: [..] Typedef_Macro_Enum;
    if !options.typedef_enums_from_macros.count && !options.infer_integer_enums && !options.typedef_enums_from_constants return result;

    known: GR_Table.Table(string, *Declaration);

    defer GR_Table.deinit(*known);

    gr_known_macros(generator, *known);

    for rule: options.typedef_enums_from_macros {
        typedef: *Declaration;
        declared: *Enum;

        for declaration: generator.global_scope.members {
            if declaration.kind == .TYPEDEF && declaration.name == rule[0] typedef = declaration;
            if declaration.kind == .ENUM && declaration.name == rule[0] declared = cast(*Enum) declaration;
        }

        if typedef && !declared {
            type := gm_underlying(typedef.type);
            if type && type.type_of_enum declared = type.type_of_enum;
        }

        if declared {
            entry: Typedef_Macro_Enum;
            entry.typedef = cast(*Declaration) declared;
            entry.existing = declared;

            for value: declared.enumerates {
                name := value.name;
                for 1..name.count if name.count > 1 && name[0] == #char "_" name = GR_String.slice(name, 1, name.count - 1);

                if name == value.name || !GR_String.begins_with(name, rule[1]) continue;

                found, macro := GR_Table.table_find(*known, name);
                if found && macro array_add(*entry.aliases, Enum_Value_Alias.{ value = value, name = name });
            }

            array_add(*result, entry);
            continue;
        }

        if !typedef {
            standalone := gr_standalone_macro_enum(rule, generator, *known);
            if standalone.members.count array_add(*result, standalone);
            else gr_free_typedef_macro_enum(standalone);

            continue;
        }

        type := gm_underlying(typedef.type);
        if !type || type.number_flags & .FLOAT || type.pointer_to continue;
        if !(type.number_flags & ._8BIT) && !(type.number_flags & ._16BIT) && !(type.number_flags & ._32BIT) && !(type.number_flags & ._64BIT) continue;

        entry: Typedef_Macro_Enum;
        entry.typedef = typedef;

        for declaration: generator.global_scope.members {
            if declaration.kind != .MACRO_DEFINITION || declaration.macro_value_result != .KEEP continue;
            if !GR_String.begins_with(declaration.name, rule[1]) || declaration.name.count == rule[1].count continue;
            if !declaration.location.file || !GR_String.contains(to_string(declaration.location), rule[2]) continue;

            value, ok := gr_macro_integer(declaration, *known, 0);
            if !ok || !gr_value_fits(value, type) continue;

            array_add(*entry.members, declaration);
            array_add(*entry.values, value);
        }

        if entry.members.count array_add(*result, entry);
        else gr_free_typedef_macro_enum(entry);
    }

    if options.typedef_enums_from_constants gr_typedef_constant_enums(generator, *result);

    gr_infer_integer_enums(generator, options, *known, groups, restating, *result);

    return result;
}

// The integer typedefs whose values the headers declare as constants named for them (`static const T T_Member = 1;`,
// as `typedef_enums_from_constants` asks): each is the enum of those constants, as flags when they are bits.
gr_typedef_constant_enums :: (generator: *Generator, result: *[..] Typedef_Macro_Enum) {
    for typedef: generator.global_scope.members {
        if typedef.kind != .TYPEDEF continue;

        type := gm_underlying(typedef.type);
        if !type || type.number_flags & .FLOAT || type.pointer_to || type.type_of_enum continue;
        if !(type.number_flags & ._8BIT) && !(type.number_flags & ._16BIT) && !(type.number_flags & ._32BIT) && !(type.number_flags & ._64BIT) continue;

        entry: Typedef_Macro_Enum;
        entry.typedef = typedef;

        prefix := tprint("%_", typedef.name);

        for declaration: generator.global_scope.members {
            if declaration.kind != .DECLARATION || declaration.storage_class != .Static || !declaration.expression || declaration.expression.kind != .LITERAL continue;
            if !GR_String.begins_with(declaration.name, prefix) continue;

            literal := cast(*Literal) declaration.expression;
            value: s64;

            if literal.literal_kind == .INTEGER value = literal.int_value;
            else if literal.literal_kind == .UNSIGNED_INTEGER value = cast(s64) literal.uint_value;
            else continue;

            if !gr_value_fits(value, type) continue;

            array_add(*entry.members, declaration);
            array_add(*entry.values, value);
        }

        if entry.members.count array_add(result, entry);
        else gr_free_typedef_macro_enum(entry);
    }
}

// The enum that `rule` of `typedef_enums_from_macros` writes when the headers declare no typedef of its name: the
// macros of the header under the prefix whose values are integers that an enum of 32 bits holds.
gr_standalone_macro_enum :: (rule: [3] string, generator: *Generator, known: *GR_Table.Table(string, *Declaration)) -> Typedef_Macro_Enum {
    entry: Typedef_Macro_Enum;
    entry.name = rule[0];

    for declaration: generator.global_scope.members {
        if declaration.kind != .MACRO_DEFINITION || declaration.macro_value_result != .KEEP continue;
        if !GR_String.begins_with(declaration.name, rule[1]) || declaration.name.count == rule[1].count continue;
        if !declaration.location.file || !GR_String.contains(to_string(declaration.location), rule[2]) continue;

        value, ok := gr_macro_integer(declaration, known, 0);
        if !ok || value < -0x80000000 || value > 0xffffffff continue;

        array_add(*entry.members, declaration);
        array_add(*entry.values, value);
    }

    return entry;
}

gr_free_typedef_macro_enum :: (enumeration: Typedef_Macro_Enum) {
    array_free(enumeration.users);
    array_free(enumeration.members);
    array_free(enumeration.aliases);
    array_free(enumeration.values);
}

gr_free_typedef_macro_enums :: (enums: [..] Typedef_Macro_Enum) {
    for enumeration: enums gr_free_typedef_macro_enum(enumeration);

    array_free(enums);
}

// Whether `value` is in the range of the integer type `type`.
gr_value_fits :: (value: s64, type: *CType) -> bool {
    bits := type.size * 8;

    if type.number_flags & .SIGNED {
        if bits >= 64 return true;

        return value >= -(1 << (bits - 1)) && value < (1 << (bits - 1));
    }

    if value < 0 return false;
    if bits >= 64 return true;

    return value < (1 << bits);
}

gr_free_macro_groups :: (groups: [..] Inferred_Macro_Group) {
    for group: groups {
        array_free(group.members);
        array_free(group.values);
    }

    array_free(groups);
}

gr_macro_from_listed_header :: (declaration: *Declaration, options: *Generate_Bindings_Options) -> bool {
    if !declaration.location.file return false;

    location := to_string(declaration.location);

    for options.infer_macro_enums if GR_String.contains(location, it) return true;

    return false;
}

// The name up to and including its first `_`, or an empty string for a name that has no such prefix: a leading
// `_` marks a name the header keeps for itself, `NO_` and `NOT_` say what is absent, so the macros under them
// are not one family (and an enum called `NO` would take the name of a constant other modules declare), and a
// single letter (`T_A`, `C_IN`) would name an enum `T` or `C`.
gr_macro_prefix :: (name: string) -> string {
    if name.count < 4 || name[0] == #char "_" return "";

    for 1..name.count - 2 if name[it] == #char "_" {
        if it < 2 return "";

        prefix := GR_String.slice(name, 0, it + 1);

        if prefix == "NO_" || prefix == "NOT_" return "";

        return prefix;
    }

    return "";
}

// Whether `value` has a single bit set.
gr_single_bit :: (value: s64) -> bool {
    return value > 0 && (value & (value - 1)) == 0;
}

// Whether `name` says its values are flags: it ends in `Flags` or `_flags`.
gr_named_for_flags :: (name: string) -> bool {
    return GR_String.ends_with(name, "Flags") || GR_String.ends_with(name, "_flags");
}

// Whether the values of `group` are the bits of a flags type: at least three single bits, every other value zero or
// a combination of those bits, and at most a quarter as many combinations as single bits (a sequence such as
// 1, 2, 3, 4, 5 has many combinations and is not flags). With `own_bits`, which a name for flags earns, two single bits
// are enough and a combination may add bits of its own, as `SDL_WINDOW_FULLSCREEN_DESKTOP` adds 0x1000 to
// `SDL_WINDOW_FULLSCREEN`; it must still include one of the single bits.
gr_group_is_flags :: (group: *Inferred_Macro_Group, own_bits := false) -> bool {
    bits: s64;
    single := 0;
    combined := 0;

    for value: group.values if gr_single_bit(value) {
        if !(bits & value) single += 1;
        bits |= value;
    }

    if single < (ifx own_bits then 2 else 3) return false;

    for value: group.values {
        if value < 0 || (value & ~bits && !(own_bits && value & bits)) return false;
        if value && !gr_single_bit(value) combined += 1;
    }

    return combined * 4 <= single;
}

// The bits a value of `enumeration` sets. Microsoft's compiler makes every C enum signed, so a value in the top bit
// reads negative there and positive elsewhere; both are the same bit.
gr_flag_bits :: (value: s64, enumeration: *Enum) -> s64 {
    integer := strip_type(enumeration.type, typedefs = true, enums = true);
    if value >= 0 || !integer || integer.size < 1 || integer.size >= 8 return value;

    return value & ((cast(s64) 1 << (integer.size * 8)) - 1);
}

// Marks the C enum `enumeration` as flags when its values, all integer literals, are bits to combine. An enum named
// for its flags (`SDL_WindowFlags`) may have combinations that add bits of their own.
gr_infer_flag_enum :: (enumeration: *Enum) {
    if enumeration.flags & .IS_ENUM_FLAGS || enumeration.enumerates.count < 3 return;

    group: Inferred_Macro_Group;

    defer array_free(group.values);

    for value: enumeration.enumerates {
        if !value || !value.expression || value.expression.kind != .LITERAL return;

        literal := cast(*Literal) value.expression;

        if literal.literal_kind == .INTEGER array_add(*group.values, gr_flag_bits(literal.int_value, enumeration));
        else if literal.literal_kind == .UNSIGNED_INTEGER array_add(*group.values, cast(s64) literal.uint_value);
        else return;
    }

    if gr_group_is_flags(*group, gr_named_for_flags(enumeration.name)) enumeration.flags |= .IS_ENUM_FLAGS;
}

// Whether the values of `group` fit the integer type an enum of it is written with.
gr_group_is_enum :: (group: *Inferred_Macro_Group) -> bool {
    for value: group.values if value < -0x80000000 || value > 0xffffffff return false;

    return true;
}

gr_group_has_negative :: (group: *Inferred_Macro_Group) -> bool {
    for value: group.values if value < 0 return true;

    return false;
}

// The group that `declaration` belongs to as an enum, and whether the enum is flags; null when it belongs to none.
gr_group_of_macro :: (groups: [..] Inferred_Macro_Group, declaration: *Declaration) -> *Inferred_Macro_Group {
    for *group: groups {
        if !gr_group_is_enum(group) continue;
        if array_find(group.members, declaration) return group;
    }

    return null;
}

// The value of the macro `declaration` when it is an integer made of literals, `<<`, `|`, `+`, `-`, `~` and
// parentheses and the names of other such macros.
gr_macro_integer :: (declaration: *Declaration, known: *GR_Table.Table(string, *Declaration), depth: int) -> s64, bool {
    if depth > 16 || !declaration.expression || declaration.expression.kind != .LITERAL return 0, false;

    literal := cast(*Literal) declaration.expression;

    // A macro kept as its value, because the value needs its C type's width or has no Jai spelling, has no tokens left to
    // read: its value is the literal.
    if literal.literal_kind != .MACRO {
        if literal.literal_kind == .INTEGER return literal.int_value, true;
        if literal.literal_kind == .UNSIGNED_INTEGER return cast,no_check(s64) literal.uint_value, true;

        return 0, false;
    }

    text := raw_string_from_macro_tokens(literal.macro_value);

    defer free(text);
    if !text.count return 0, false;

    parser := Integer_Parser.{ text = text, known = known, depth = depth };
    value, ok := gr_parse_or(*parser);

    if !ok return 0, false;

    gr_skip_spaces(*parser);

    return value, parser.at == parser.text.count;
}

Integer_Parser :: struct {
    text: string;
    at: s64;
    known: *GR_Table.Table(string, *Declaration);
    depth: int;
}

gr_skip_spaces :: (parser: *Integer_Parser) {
    while parser.at < parser.text.count && parser.text[parser.at] == #char " " parser.at += 1;
}

gr_peek :: (parser: *Integer_Parser, symbol: string) -> bool {
    gr_skip_spaces(parser);
    if parser.at + symbol.count > parser.text.count return false;

    return GR_String.slice(parser.text, parser.at, symbol.count) == symbol;
}

gr_parse_or :: (parser: *Integer_Parser) -> s64, bool {
    value, ok := gr_parse_shift(parser);
    if !ok return 0, false;

    while gr_peek(parser, "|") && !gr_peek(parser, "||") {
        parser.at += 1;

        other, other_ok := gr_parse_shift(parser);
        if !other_ok return 0, false;

        value |= other;
    }

    return value, true;
}

gr_parse_shift :: (parser: *Integer_Parser) -> s64, bool {
    value, ok := gr_parse_sum(parser);
    if !ok return 0, false;

    while gr_peek(parser, "<<") {
        parser.at += 2;

        amount, amount_ok := gr_parse_sum(parser);
        if !amount_ok || amount < 0 || amount > 62 return 0, false;

        value <<= amount;
    }

    return value, true;
}

gr_parse_sum :: (parser: *Integer_Parser) -> s64, bool {
    value, ok := gr_parse_unary(parser);
    if !ok return 0, false;

    while gr_peek(parser, "+") || gr_peek(parser, "-") {
        minus := parser.text[parser.at] == #char "-";

        parser.at += 1;

        other, other_ok := gr_parse_unary(parser);
        if !other_ok return 0, false;

        value = ifx minus then value - other else value + other;
    }

    return value, true;
}

gr_parse_unary :: (parser: *Integer_Parser) -> s64, bool {
    if gr_peek(parser, "~") {
        parser.at += 1;

        value, ok := gr_parse_unary(parser);
        return ~value, ok;
    }

    if gr_peek(parser, "-") {
        parser.at += 1;

        value, ok := gr_parse_unary(parser);
        return -value, ok;
    }

    if gr_peek(parser, "(") {
        parser.at += 1;

        value, ok := gr_parse_or(parser);
        if !ok || !gr_peek(parser, ")") return 0, false;

        parser.at += 1;

        return value, true;
    }

    gr_skip_spaces(parser);

    start := parser.at;

    while parser.at < parser.text.count && (is_alnum(parser.text[parser.at]) || parser.text[parser.at] == #char "_") parser.at += 1;

    word := GR_String.slice(parser.text, start, parser.at - start);
    if !word.count return 0, false;

    if word[0] >= #char "0" && word[0] <= #char "9" return gr_integer_literal(word);

    found, other := GR_Table.table_find(parser.known, word);
    if !found return 0, false;

    return gr_macro_integer(other, parser.known, parser.depth + 1);
}

// A C integer literal: decimal, hexadecimal or octal, with the `u` and `l` suffixes.
gr_integer_literal :: (word: string) -> s64, bool {
    digits := word;

    while digits.count > 1 && (digits[digits.count - 1] == #char "u" || digits[digits.count - 1] == #char "U" || digits[digits.count - 1] == #char "l" || digits[digits.count - 1] == #char "L") digits.count -= 1;

    base := 10;

    if digits.count > 2 && digits[0] == #char "0" && (digits[1] == #char "x" || digits[1] == #char "X") {
        base = 16;
        digits = GR_String.slice(digits, 2, digits.count - 2);
    } else if digits.count > 1 && digits[0] == #char "0" {
        base = 8;
        digits = GR_String.slice(digits, 1, digits.count - 1);
    }

    value: s64;

    for digits {
        digit: s64;

        if it >= #char "0" && it <= #char "9" digit = it - #char "0";
        else if it >= #char "a" && it <= #char "f" digit = it - #char "a" + 10;
        else if it >= #char "A" && it <= #char "F" digit = it - #char "A" + 10;
        else return 0, false;

        if digit >= base return 0, false;

        value = value * base + digit;
    }

    return value, true;
}

// Gives a flags enum an unsigned type of the size the compiler gave it, so it is the same type whatever sign the system's
// compiler picks, and writes a value that was negative as its bits.
gr_unsigned_flags :: (generator: *Generator, owner: *Generator_Session.Session, enumeration: *Enum) {
    if !(enumeration.flags & .IS_ENUM_FLAGS) || !enumeration.type return;

    integer := strip_type(enumeration.type, typedefs = true, enums = true);
    if !integer || !(integer.number_flags & .SIGNED) || integer.number_flags & .FLOAT return;

    unsigned: *CType;

    if integer.size == {
        case 1; unsigned = generator.type_def_u8;
        case 2; unsigned = generator.type_def_u16;
        case 4; unsigned = generator.type_def_u32;
        case 8; unsigned = generator.type_def_u64;
        case; return;
    }

    for value: enumeration.enumerates {
        if !value || !value.expression || value.expression.kind != .LITERAL continue;

        literal := cast(*Literal) value.expression;
        if literal.literal_kind != .INTEGER || literal.int_value >= 0 continue;

        // A macro may share the value, so it is not changed in place.
        bits := Generator_Session.new_owned(owner, Literal);
        bits.* = literal.*;
        bits.literal_kind = .UNSIGNED_INTEGER;
        bits.uint_value = cast,no_check(u64) gr_flag_bits(literal.int_value, enumeration);

        if integer.size == 8 bits.uint_value = (cast(*u64) *literal.int_value).*;

        value.expression = cast(*Expression) bits;
    }

    enumeration.type = unsigned;
}
