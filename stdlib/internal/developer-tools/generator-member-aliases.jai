#scope_module
#import "Basic";
Member_Overlays :: #import "Extensions/Member_Overlays";

// An object-like macro whose value is a path of members, `#define sa_handler __sigaction_u.__sa_handler`: C code
// writes `act.sa_handler` for `act.__sigaction_u.__sa_handler`.
GR_Member_Alias :: struct {
    name: string;
    path: [..] string;
}

// Writes each such macro as a member of every record that has the first member of its path, laid over the member
// the path names (`#overlay (__sigaction_u.__sa_handler) sa_handler: ...`), so `act.sa_handler` reads and writes the
// same bytes as in C. A path that ends in the `tv_sec` of a named record names that record. A record that already has a member of that name is left as it is.
gr_member_aliases :: (generator: *Generator, owner: *Generator_Session.Session) {
    aliases: [..] GR_Member_Alias;

    defer {
        for alias: aliases array_free(alias.path);
        array_free(aliases);
    }

    for declaration: generator.global_scope.members {
        alias, found := gr_member_alias_of_macro(owner, declaration);
        if found array_add(*aliases, alias);
    }

    if !aliases.count return;

    for declaration: generator.global_scope.members gr_alias_members_in(owner, declaration, aliases, 0);
}

// The alias a macro defines: an identifier, then `.` and an identifier any number of times, and nothing else.
gr_member_alias_of_macro :: (owner: *Generator_Session.Session, declaration: *Declaration) -> GR_Member_Alias, bool {
    result: GR_Member_Alias;

    if !declaration || declaration.kind != .MACRO_DEFINITION || !declaration.expression return result, false;

    literal := cast(*Literal) declaration.expression;
    tokens := literal.macro_value.tokens;

    if tokens.count < 3 || tokens.count % 2 == 0 return result, false;

    unit := gm_token_unit();
    if !unit return result, false;

    for token, index: tokens {
        spelling := clang_getTokenSpelling(unit, token);
        text := to_string(clang_getCString(spelling));
        valid := ifx index % 2 == 0 then clang_getTokenKind(token) == .Identifier else text == ".";

        if valid && index % 2 == 0 array_add(*result.path, Generator_Session.copy_text(owner, text));

        clang_disposeString(spelling);

        if !valid {
            array_free(result.path);
            return result, false;
        }
    }

    result.name = declaration.name;

    return result, true;
}

gr_alias_members_in :: (owner: *Generator_Session.Session, declaration: *Declaration, aliases: [] GR_Member_Alias, depth: int) {
    if !declaration || depth > 64 return;

    if declaration.kind == .NAMESPACE {
        for member: (cast(*Namespace) declaration).declarations gr_alias_members_in(owner, member, aliases, depth + 1);
        return;
    }

    if declaration.kind != .STRUCT return;

    record := cast(*Struct) declaration;

    for member: record.declarations if member && member.kind == .STRUCT gr_alias_members_in(owner, member, aliases, depth + 1);

    if (record.flags & .IS_UNION) != 0 || record.parents.count > 0 || record.template_type_params.count > 0 return;

    // Collected first: the members added below are not searched.
    count := record.declarations.count;

    for alias: aliases gr_add_member_alias(owner, record, alias, count);
}

// The data member of `record` named `name`, or null. Bit-fields and static members are not members to lay over.
gr_data_member :: (record: *Struct, name: string, count: int) -> *Declaration {
    for member, index: record.declarations {
        if index >= count break;
        if !member || member.kind != .DECLARATION || member.storage_class == .Static || (member.decl_flags & .IS_METADATA) != 0 continue;
        if member.name == name return ifx member.bitfield_width < 0 then member else null;
    }

    return null;
}

gr_add_member_alias :: (owner: *Generator_Session.Session, record: *Struct, alias: GR_Member_Alias, count: int) {
    for member: record.declarations {
        if member && (member.name == alias.name || member.output_name == alias.name) return;
    }

    first := gr_data_member(record, alias.path[0], count);
    if !first || !first.type return;

    type := first.type;
    offset := first.bit_offset_in_parent;
    names: [..] string;

    defer array_free(names);

    array_add(*names, first.output_name);

    for index: 1..alias.path.count - 1 {
        holder := gm_underlying(type);
        if !holder || !holder.type_of_struct return;

        inner := holder.type_of_struct;

        // A macro for the seconds of a named timestamp (`#define st_mtime st_mtim.tv_sec`) names the whole timestamp, as
        // the public bindings of `stat_t` do: `info.st_mtime.tv_sec` and `info.st_mtime.tv_nsec` both work.
        if index == alias.path.count - 1 && alias.path[index] == "tv_sec" && inner.name.count > 0 break;

        next := gr_data_member(inner, alias.path[index], inner.declarations.count);

        if !next || !next.type return;

        if offset >= 0 && next.bit_offset_in_parent >= 0 then offset += next.bit_offset_in_parent;
        else offset = -1;

        array_add(*names, next.output_name);
        type = next.type;
    }

    path: String_Builder;

    for name, index: names {
        if index > 0 append(*path, ".");
        append(*path, name);
    }

    gr_append_overlay(owner, record, alias.name, type, offset, builder_to_string(*path));
}

// Adds to `record` a member `name` of `type` at bit `offset` (negative when unknown), laid over the member that the
// path `place` names in the output, such as `action_u.handler`.
gr_append_overlay :: (owner: *Generator_Session.Session, record: *Struct, name: string, type: *CType, offset: s64, place: string) {
    member := Generator_Session.new_owned(owner, Declaration);
    member.kind = .DECLARATION;
    member.parent = cast(*Declaration) record;
    member.name = Generator_Session.copy_text(owner, name);
    member.output_name = Generator_Session.copy_text(owner, avoid_reserved_names(name));
    member.type = type;
    member.bit_offset_in_parent = offset;
    member.field_alignment = type.alignment;
    member.location = record.location;

    // In a packed record the member is less aligned than its type, and so is the overlay.
    if record.type && record.type.alignment > 0 && type.alignment > record.type.alignment member.explicit_field_alignment = record.type.alignment;

    if offset < 0 member.decl_flags |= .OMIT_FROM_CHECKS;

    // The overlay names its target by the path written in the output.
    target := Generator_Session.new_owned(owner, Declaration);
    target.kind = .DECLARATION;
    target.decl_flags = .IS_METADATA | .OMIT_FROM_OUTPUT;
    target.output_name = Generator_Session.copy_text(owner, place);

    Generator_Session.append_owned(owner, *record.declarations, member);
    Generator_Session.append_owned(owner, *record.overlays, Declaration_Overlay.{ member, target });
}

// Adds each member of `member_overlays` (the list of `Extensions/Member_Overlays`) to its record. Returns false after
// logging the entry that cannot be added: the record or the member it lies over does not exist, the record already has
// a member of that name, the type is not an integer type or it reaches past the struct or union that holds the member.
gr_member_overlays :: (generator: *Generator, owner: *Generator_Session.Session) -> bool {
    for entry: Member_Overlays.member_overlays {
        record: *Struct;

        for declaration: generator.global_scope.members {
            found := gr_find_record(declaration, entry.record, 0);
            if found && (!record || found.declarations.count > record.declarations.count) record = found;
        }

        label := tprint("%.% over %", entry.record, entry.member, entry.over);

        if !record {
            log_error("Bindings_Generator: member overlay %: no record named %\n", label, entry.record);
            return false;
        }

        if gr_find_member(record, entry.member, 0) {
            log_error("Bindings_Generator: member overlay %: % already has a member of that name\n", label, entry.record);
            return false;
        }

        target, holder := gr_find_member(record, entry.over, 0);

        if !target || !target.type {
            log_error("Bindings_Generator: member overlay %: % has no member named %\n", label, entry.record, entry.over);
            return false;
        }

        type, valid := gr_integer_type(owner, entry.type);

        if !valid {
            log_error("Bindings_Generator: member overlay %: % is not an integer type (u8 to u64, s8 to s64)\n", label, entry.type);
            return false;
        }

        offset := target.bit_offset_in_parent;

        if offset < 0 || !holder.type || holder.type.size < 0 {
            log_error("Bindings_Generator: member overlay %: the layout of the member it lies over is unknown\n", label);
            return false;
        }

        if offset / 8 + type.size > holder.type.size {
            log_error("Bindings_Generator: member overlay %: % bytes at byte % reach past the % bytes of the record that holds %\n", label, type.size, offset / 8, holder.type.size, entry.over);
            return false;
        }

        gr_append_overlay(owner, holder, entry.member, type, offset, target.output_name);
    }

    return true;
}

// The struct or union named `name` that `declaration` is or contains, with its members.
gr_find_record :: (declaration: *Declaration, name: string, depth: int) -> *Struct {
    if !declaration || depth > 64 return null;

    if declaration.kind == .NAMESPACE {
        for member: (cast(*Namespace) declaration).declarations {
            found := gr_find_record(member, name, depth + 1);
            if found return found;
        }

        return null;
    }

    if declaration.kind == .STRUCT && declaration.name == name return cast(*Struct) declaration;

    return null;
}

// The data member of `record` named `name`, looking through its unnamed unions and structs, with the record that
// holds it. Null when there is none.
gr_find_member :: (record: *Struct, name: string, depth: int) -> *Declaration, *Struct {
    if depth > 64 return null, null;

    member := gr_data_member(record, name, record.declarations.count);
    if member return member, record;

    for inner: record.declarations {
        if !inner || inner.kind != .STRUCT || inner.name.count continue;

        found, holder := gr_find_member(cast(*Struct) inner, name, depth + 1);
        if found return found, holder;
    }

    return null, null;
}

// The integer type that `text` (`u8` to `u64`, `s8` to `s64`) names.
gr_integer_type :: (owner: *Generator_Session.Session, text: string) -> *CType, bool {
    if text.count < 2 || (text[0] != #char "u" && text[0] != #char "s") return null, false;

    width: string;
    width.data = text.data + 1;
    width.count = text.count - 1;

    bytes: s64;
    if width == "8" bytes = 1;
    else if width == "16" bytes = 2;
    else if width == "32" bytes = 4;
    else if width == "64" bytes = 8;
    else return null, false;

    type := Generator_Session.new_owned(owner, CType);
    type.size = bytes;
    type.alignment = bytes;
    type.number_flags = ifx bytes == 1 then ._8BIT else ifx bytes == 2 then ._16BIT else ifx bytes == 4 then ._32BIT else ._64BIT;
    if text[0] == #char "s" type.number_flags |= .SIGNED;

    return type, true;
}
