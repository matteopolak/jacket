#scope_module

// The convention of `infer_integer_enums` that types a member, where the headers have no typedef to carry the values.
// A record's member that is named for the first letter of the record and a word (`d_type` of `dirent`, `e_type` of
// `elf_header`) takes the values written under the initials (`DT_*`, `ET_*`): macros, or the enumerators of an
// anonymous C enum. The enum has the member's integer type, so the record's layout does not change, and every record
// with that member takes it.
//
// The values must be declared by a header of the record's name (`dirent.h` and `bits/dirent.h`, or `sys/dirent.h`
// alone), so that initials that happen to match another header's macros (`e_flag` and `EF_*`) give nothing. A prefix
// that members of two names stand for, macros that share a value, and a value that does not fit the member leave the
// member an integer. A group needs at least three values, as for typedefs.

// A member and the prefix its name stands for.
Member_Claim :: struct {
    member: *Declaration;
    type: *CType;
    prefix: string;
    // The name of the record's header without its folder and extension.
    header: string;
}

// The part of the path of a header that is its name without folder and extension: `dirent` of
// `/usr/include/bits/dirent.h:12:3`.
gr_stem_of :: (path: string) -> string {
    start := 0;
    end := path.count;

    for byte, index: cast([] u8) path {
        if byte == #char "/" || byte == #char "\\" start = index + 1;
    }

    for index: start..path.count - 1 {
        if path[index] == #char "." || path[index] == #char ":" {
            end = index;
            break;
        }
    }

    return GR_String.slice(path, start, end - start);
}

// A copy of the name of the header that declares `declaration`, added to `owned`.
gr_header_stem :: (declaration: *Declaration, owned: *[..] string) -> string {
    if !declaration.location.file return "";

    path := to_string(declaration.location);

    defer free(path);

    result := GR_String.copy_string(gr_stem_of(path));

    array_add(owned, result);

    return result;
}

// Whether the header that declares `declaration` has the name `stem`.
gr_declared_in :: (declaration: *Declaration, stem: string) -> bool {
    if !declaration.location.file return false;

    path := to_string(declaration.location);

    defer free(path);

    return gr_stem_of(path) == stem;
}

// The integer type of `member` when a convention may turn it into an enum: a field that is a plain integer and no
// bit-field, size, offset or address.
gr_member_type :: (member: *Declaration) -> *CType {
    if member.kind != .DECLARATION || member.bitfield_width >= 0 || !member.type return null;

    chain := member.type;

    while chain && chain.type_of_typedef {
        if gr_address_sized_name(chain.type_of_typedef.name) return null;

        chain = chain.type_of_typedef.type;
    }

    type := gm_underlying(member.type);
    if !type || type.pointer_to || type.type_of_enum || type.type_of_struct || type.array_element_type || type.type_of_function return null;
    if type.flags & .BOOL || type.number_flags & .FLOAT return null;
    if !(type.number_flags & ._8BIT) && !(type.number_flags & ._16BIT) && !(type.number_flags & ._32BIT) && !(type.number_flags & ._64BIT) return null;

    return type;
}

gr_to_upper :: (c: u8) -> u8 {
    return ifx gr_is_lower(c) then c - 32 else c;
}

// The prefix, ending in `_`, that the member `member` of the record `record` stands for: the capital initials of its
// words, when its first word is the record's first letter. `d_type` of `dirent` is `DT_`. Empty for any other member.
// The prefix is a copy that is added to `owned`.
gr_member_prefix :: (record: string, member: string, owned: *[..] string) -> string {
    words := gr_name_words(member);

    defer array_free(words);

    if words.count < 2 || words[0].count != 1 return "";

    name := record;

    while name.count > 1 && name[0] == #char "_" name = GR_String.slice(name, 1, name.count - 1);

    if !name.count || gr_to_upper(name[0]) != gr_to_upper(words[0][0]) return "";

    letters: [..] u8;

    defer array_free(letters);

    for word: words array_add(*letters, gr_to_upper(word[0]));

    array_add(*letters, #char "_");

    text: string;
    text.data = letters.data;
    text.count = letters.count;

    result := GR_String.copy_string(text);

    array_add(owned, result);

    return result;
}

// The value of an enumerator written as an integer literal.
gr_enumerator_value :: (value: *Declaration) -> s64, bool {
    if !value || !value.expression || value.expression.kind != .LITERAL return 0, false;

    literal := cast(*Literal) value.expression;

    if literal.literal_kind == .INTEGER return literal.int_value, true;
    if literal.literal_kind == .UNSIGNED_INTEGER return cast(s64) literal.uint_value, true;

    return 0, false;
}

// The anonymous C enum whose enumerators all begin with `prefix`, at least three of them with values that `type` holds.
gr_anonymous_enum_of :: (generator: *Generator, prefix: string, type: *CType, header: string) -> *Enum {
    for declaration: generator.global_scope.members {
        if declaration.kind != .ENUM || declaration.name.count || !gr_declared_in(declaration, header) continue;

        enumeration := cast(*Enum) declaration;

        if enumeration.enumerates.count < 3 continue;

        fits := true;

        for value: enumeration.enumerates {
            number, ok := gr_enumerator_value(value);
            if !ok || !GR_String.begins_with(value.name, prefix) || !gr_value_fits(number, type) fits = false;
        }

        if fits return enumeration;
    }

    return null;
}

gr_collect_member_claims :: (record: *Declaration, claims: *[..] Member_Claim, owned: *[..] string) {
    if record.kind != .STRUCT return;

    structure := cast(*Struct) record;

    for member: structure.declarations {
        if member.kind == .STRUCT {
            gr_collect_member_claims(member, claims, owned);
            continue;
        }

        type := gr_member_type(member);
        if !type continue;

        prefix := gr_member_prefix(record.name, member.name, owned);
        if prefix.count array_add(claims, Member_Claim.{ member = member, type = type, prefix = prefix, header = gr_header_stem(record, owned) });
    }
}

// Adds to `entries` the enums of members that the headers' macros give values, and writes the anonymous C enums that
// give a member its values as the member's type. The macros that entries already have are left to them.
gr_infer_member_enums :: (generator: *Generator, options: *Generate_Bindings_Options, known: *GR_Table.Table(string, *Declaration), groups: [..] Inferred_Macro_Group, restating: *Convention_Claims, claims: *Convention_Claims, owned: *[..] string, entries: *[..] Typedef_Macro_Enum) {
    members: [..] Member_Claim;

    defer array_free(members);

    for declaration: generator.global_scope.members gr_collect_member_claims(declaration, *members, owned);

    first_new := entries.count;

    for claim, index: members {
        first := true;
        for 0..index - 1 if members[it].prefix == claim.prefix first = false;
        if !first continue;

        // Each member name that stands for the prefix, and whether its members agree on their type.
        names: [..] string;
        users: [..] *Declaration;
        agree := true;

        defer array_free(names);
        defer array_free(users);

        for other: members if other.prefix == claim.prefix {
            if !array_find(names, other.member.name) array_add(*names, other.member.name);

            array_add(*users, other.member);

            if other.header != claim.header || other.type.size != claim.type.size || (other.type.number_flags & .SIGNED) != (claim.type.number_flags & .SIGNED) agree = false;
        }

        if names.count > 1 {
            if options.log_unplaced_enums {
                joined := GR_String.join(..names, separator = "`, `");

                defer free(joined);

                log("Bindings_Generator: note: macros of `%*` could be the values of the members `%`; they stay constants\n", claim.prefix, joined);
            }

            continue;
        }

        if !agree continue;

        anonymous := gr_anonymous_enum_of(generator, claim.prefix, claim.type, claim.header);

        if anonymous {
            anonymous.type = claim.type;

            for users it.type = gm_enum_identifier_type(anonymous);
            continue;
        }

        // Only the macros of a header of the record's name are candidates.
        source: [..] *Declaration;

        defer array_free(source);

        for declaration: generator.global_scope.members if declaration.kind == .MACRO_DEFINITION && gr_declared_in(declaration, claim.header) array_add(*source, declaration);

        entry, repeated := gr_prefixed_entry(null, claim.type, claim.prefix, source, known, groups, restating, claims);

        if repeated && options.log_unplaced_enums log("Bindings_Generator: note: macros of `%*` could be the values of member `%` but some share a value; they stay constants\n", claim.prefix, names[0]);

        if !entry.members.count {
            gr_free_typedef_macro_enum(entry);
            continue;
        }

        // The enum is named for the prefix, as the names of macro groups are, and no declaration may have the name.
        entry.name = GR_String.slice(entry.members[0].name, 0, claim.prefix.count - 1);

        taken := false;

        for declaration: generator.global_scope.members if declaration.name == entry.name && declaration.kind != .MACRO_DEFINITION taken = true;

        if taken {
            gr_free_typedef_macro_enum(entry);
            continue;
        }

        entry.type = claim.type;

        for users array_add(*entry.users, it);

        gr_claim_entry(entry, claims);
        array_add(entries, entry);
    }

    added: [] Typedef_Macro_Enum = .{ count = entries.count - first_new, data = entries.data + first_new };

    GR_Sort.quick_sort(added, (a: Typedef_Macro_Enum, b: Typedef_Macro_Enum) -> s64 {
        return GR_String.compare(a.name, b.name);
    });
}
