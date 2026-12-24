#scope_module

proto_SCALARS :: string.["int32", "int64", "uint32", "uint64", "sint32", "sint64", "fixed32", "fixed64", "sfixed32", "sfixed64", "float", "double", "bool", "string", "bytes"];
proto_JAI_TYPES :: string.["s32", "s64", "u32", "u64", "s32", "s64", "u32", "u64", "s32", "s64", "float32", "float64", "bool", "string", "[] u8"];
proto_KEYWORDS :: string.["if", "ifx", "code_of", "initializer_of", "is_constant", "interface", "else", "for", "while", "loop", "break", "continue", "return", "defer", "using", "struct", "union", "enum", "enum_flags", "flags", "type", "Type", "true", "false", "null", "cast", "autocast", "xx", "new", "delete", "remove", "then", "case", "inline", "no_inline", "bake", "sizeof", "size_of", "type_of", "type_info", "align_of", "void", "bool", "int", "s8", "s16", "s32", "s64", "u8", "u16", "u32", "u64", "float", "float32", "float64", "string", "Any", "Context", "Code", "it", "it_index", "operator", "push_context", "push_allocator", "context", "reschedule", "yield", "assert", "debug", "print", "log"];

// Buckets index the fixed keyword list. Exact comparison handles hash collisions.
proto_KEYWORD_BUCKETS :: #run -> [128] s64 {
    result: [128] s64;
    for *result it.* = -1;

    for proto_KEYWORDS {
        bucket := (it.count * 17 + cast(s64) it[0] * 3 + it[it.count - 1]) % result.count;
        result[bucket] = it_index;
    }

    return result;
};

proto_KEYWORD_PREVIOUS :: #run -> [proto_KEYWORDS.count] s64 {
    heads: [128] s64;
    for *heads it.* = -1;

    result: [proto_KEYWORDS.count] s64;

    for proto_KEYWORDS {
        bucket := (it.count * 17 + cast(s64) it[0] * 3 + it[it.count - 1]) % heads.count;
        result[it_index] = heads[bucket];
        heads[bucket] = it_index;
    }

    return result;
};

proto_jai_name :: (name: string) -> string {
    if begins_with(name, "proto_") return proto_schema_format("%_", name);

    if name.count {
        bucket := (name.count * 17 + cast(s64) name[0] * 3 + name[name.count - 1]) % proto_KEYWORD_BUCKETS.count;
        index := proto_KEYWORD_BUCKETS[bucket];

        while index >= 0 {
            if name == proto_KEYWORDS[index] return proto_schema_format("%_", name);
            index = proto_KEYWORD_PREVIOUS[index];
        }
    }

    return name;
}

proto_qualified_jai :: (name: string) -> string {
    parts := split(name, ".");
    b: String_Builder;

    for parts {
        if it_index append(*b, ".");
        append(*b, proto_jai_name(it));
    }

    return builder_to_string(*b);
}

proto_upper :: (name: string) -> string {
    bytes := copy_string(name);
    for *bytes if it.* >= #char "a" && it.* <= #char "z" it.* -= 32;
    return bytes;
}

proto_snake_upper :: (name: string) -> string {
    b: String_Builder;

    for name {
        c := it;
        if it_index && c >= #char "A" && c <= #char "Z" {
            prev := name[it_index - 1];
            next_lower := it_index + 1 < name.count && name[it_index + 1] >= #char "a" && name[it_index + 1] <= #char "z";
            if (prev >= #char "a" && prev <= #char "z") || proto_digit(prev) || (prev >= #char "A" && prev <= #char "Z" && next_lower) append(*b, "_");
        }

        if c >= #char "a" && c <= #char "z" c -= 32;

        append(*b, string.{ 1, *c });
    }

    return builder_to_string(*b);
}

proto_find_type :: (s: *proto_Schema, initial_scope: string, input_name: string, source: *proto_Source) -> *proto_Node {
    scope := initial_scope;
    name := input_name;

    if begins_with(name, ".") {
        name = slice(name, 1, name.count - 1);
        found := proto_symbols.find(*s.names, name);
        if found && !found.*.synthetic && found.*.kind != .EXTENSION && proto_visible(source, found.*.source) return found.*;

        return null;
    }

    while true {
        full := proto_join_name(scope, name);
        found := proto_symbols.find(*s.names, full);

        if found && !found.*.synthetic && found.*.kind != .EXTENSION && proto_visible(source, found.*.source) return found.*;

        if !scope.count break;

        last: s64 = -1;
        for scope if it == #char "." last = it_index;
        if last < 0 scope = "";
        else scope = slice(scope, 0, last);
    }

    return null;
}

// A numeric default as generated code spells it. A leading zero makes a .proto integer octal,
// which Jai would read as decimal; every other form means the same in both.
proto_decimal_default :: (text: string) -> string, bool {
    start: s64;
    if text.count && (text[0] == #char "-" || text[0] == #char "+") start = 1;

    if text.count - start < 2 || text[start] != #char "0" return text, true;

    for start + 1..text.count - 1 if !proto_digit(text[it]) return text, true;

    value: u64;

    for start + 1..text.count - 1 {
        digit := cast(u64) (text[it] - #char "0");
        if digit > 7 || value > (0xffff_ffff_ffff_ffff - digit) / 8 return "", false;

        value = value * 8 + digit;
    }

    return copy_string(tprint("%%", slice(text, 0, start), value)), true;
}

// A float default with digits on both sides of its point, as Jai needs: `.5` and `5.` are
// valid in a .proto file.
proto_whole_point :: (text: string) -> string {
    b: String_Builder;

    for text {
        if it == #char "." && (!it_index || !proto_digit(text[it_index - 1])) append(*b, "0");
        append(*b, it);
        if it == #char "." && (it_index + 1 == text.count || !proto_digit(text[it_index + 1])) append(*b, "0");
    }

    return builder_to_string(*b);
}

proto_field_type :: (f: *proto_Field) -> string {
    if f.target {
        if f.target.kind == .MESSAGE {
            if f.repeated return f.target.ref;
            return proto_schema_format("*%", f.target.ref);
        }

        return f.target.ref;
    }

    for proto_SCALARS if it == f.scalar return proto_JAI_TYPES[it_index];

    return "s32";
}

proto_field_kind :: (f: *proto_Field) -> string {
    if f.wire_kind.count return f.wire_kind;

    if proto_is_message(f) {
        if f.features.message == "DELIMITED" return "GROUP";
        return "MESSAGE";
    }

    if f.target && f.target.features.enums == "CLOSED" return "CLOSED_ENUM";
    if f.scalar == "string" && f.features.utf8 == "NONE" return "RAW_STRING";
    if f.target return "ENUM";

    return proto_upper(f.scalar);
}

proto_is_message :: (f: *proto_Field) -> bool {
    return f.target && f.target.kind == .MESSAGE;
}

proto_packable :: (f: *proto_Field) -> bool {
    return !proto_is_message(f) && f.scalar != "string" && f.scalar != "bytes" && !f.map_entry;
}

proto_field_wire :: (f: *proto_Field) -> s64 {
    if proto_is_message(f) && f.features.message == "DELIMITED" return 3;
    if proto_is_message(f) || f.map_entry || f.scalar == "string" || f.scalar == "bytes" return 2;
    if f.scalar == "fixed64" || f.scalar == "sfixed64" || f.scalar == "double" return 1;
    if f.scalar == "fixed32" || f.scalar == "sfixed32" || f.scalar == "float" return 5;

    return 0;
}

proto_resolve_schema :: (s: *proto_Schema) { // jailint: allow(cognitive_complexity)
    proto_resolve_features(s);

    if s.options.map == .CUSTOM {
        if !s.options.map_module.count || !s.options.map_type.count || !s.options.map_insert.count || !s.options.map_deinit.count {
            proto_schema_fail(s, .{ path = s.options.path, line = 1, column = 1 }, "CUSTOM maps require MAP_MODULE, MAP_TYPE, MAP_INSERT and MAP_DEINIT");
            return;
        }
    }

    // These names are the public generator API and module parameters in this same scope.

    // Every package and each of its dotted ancestors, mapped to the first root declared under it.
    package_roots: proto_symbols.Map(string, *proto_Node);

    for root: s.roots {
        package := root.package;

        while package.count {
            first, added := proto_symbols.entry(*package_roots, package);
            if added first.* = root;

            last: s64 = -1;
            for package if it == #char "." last = it_index;
            if last < 0 break;

            package.count = last;
        }
    }

    for root: s.roots {
        root_package := root.package;
        for root_package if it == #char "." {
            root_package = slice(root_package, 0, it_index);
            break;
        }

        for proto_RESERVED_API {
            if root_package == it proto_schema_fail(s, root.token, "package name is reserved by the Schema module API");
            if !root.package.count && root.name == it proto_schema_fail(s, root.token, "type name is reserved by the Schema module API");
        }

        other := proto_symbols.find(*package_roots, root.full);
        if other proto_schema_fail(s, other.*.token, "package and type have the same name");
    }

    for node: s.nodes {
        node.jai = proto_qualified_jai(node.full);
        if proto_symbols.find(*s.names, node.full) || proto_symbols.find(*s.jai_names, node.jai) proto_schema_fail(s, node.token, "duplicate type name after Jai renaming");
        proto_symbols.insert(*s.names, node.full, node);
        proto_symbols.insert(*s.jai_names, node.jai, node);
    }

    proto_resolve_services(s);
    proto_name_references(s);

    for node: s.nodes {

        if node.kind == .ENUM {
            if !node.values.count || (node.features.enums == "OPEN" && node.values[0].value != 0) proto_schema_fail(s, node.token, "the first proto3 enum value must be zero");

            prefix := proto_schema_format("%_", proto_snake_upper(node.name));

            for *v: node.values {
                original_name := v.name;

                if s.options.strip_enum_prefix && begins_with(v.name, prefix) && v.name.count > prefix.count && !proto_digit(v.name[prefix.count]) {
                    stripped := slice(v.name, prefix.count, v.name.count - prefix.count);

                    // Keep the full name when another value already uses the short one (aliases often do).
                    taken := false;

                    for other: node.values if other.name == stripped taken = true;
                    if !taken v.name = stripped;
                }

                v.name = proto_jai_name(v.name);
                if v.value < -2147483648 || v.value > 2147483647 proto_schema_fail(s, v.token, "enum value exceeds s32");

                for other: node.values {
                    if other.token.line == v.token.line && other.token.column == v.token.column break;
                    if other.name == v.name proto_schema_fail(s, v.token, "duplicate enum value name");
                    if other.value == v.value && !node.allow_alias proto_schema_fail(s, v.token, "duplicate enum number requires allow_alias");
                }

                for node.reserved if v.value >= it.first && v.value <= it.last proto_schema_fail(s, v.token, "reserved enum number is used");
                for node.reserved_names if original_name == it proto_schema_fail(s, v.token, "reserved enum name is used");

            }

            continue;
        }

        for name: node.oneofs {
            for i: 0..it_index - 1 if proto_jai_name(node.oneofs[i]) == proto_jai_name(name) proto_schema_fail(s, node.token, "duplicate oneof name after Jai renaming");
            for child: node.children if proto_jai_name(child.name) == proto_jai_name(name) proto_schema_fail(s, child.token, "oneof and nested type have the same name");
        }

        for f: node.fields {
            f.jai = proto_jai_name(f.name);
            if f.oneof.count f.jai = proto_oneof_name(f.name);
            if f.number <= 0 || f.number > 536870911 || (f.number >= 19000 && f.number <= 19999) proto_schema_fail(s, f.token, "invalid or reserved field number");

            for other: node.fields {
                if other == f break;
                if other.number == f.number proto_schema_fail(s, f.token, "duplicate field number");
                if other.name == f.name || other.jai == f.jai proto_schema_fail(s, f.token, "duplicate field name after Jai renaming");
            }

            for node.reserved if f.number >= it.first && f.number <= it.last proto_schema_fail(s, f.token, "reserved field number is used");
            for node.reserved_names if f.name == it proto_schema_fail(s, f.token, "reserved field name is used");

            for name: node.oneofs {
                if f.name == name proto_schema_fail(s, f.token, "field and oneof have the same name");
            }

            for child: node.children if proto_jai_name(child.name) == f.jai proto_schema_fail(s, f.token, "field and nested type have the same name");

            if f.map_entry {
                if f.explicit_packed proto_schema_fail(s, f.token, "packed does not apply to maps");
                continue;
            }

            for proto_SCALARS if it == f.type_name f.scalar = it;

            if !f.scalar.count {
                f.target = proto_find_type(s, node.full, f.type_name, node.source);
                if !f.target proto_schema_fail(s, f.token, proto_schema_format("unknown type '%'", f.type_name));
            }

            if f.has_default && (f.repeated || f.oneof.count || proto_is_message(f) || !f.optional) proto_schema_fail(s, f.token, "defaults require explicit scalar presence");

            if f.target && f.target.kind == .ENUM && f.has_default {
                found := false;

                for f.target.values if it.token.text == f.default_value {
                    f.default_value = proto_schema_format("cast(%) %", proto_field_type(f), it.value);
                    found = true;
                    break;
                }

                if !found proto_schema_fail(s, f.token, "unknown enum default");
            }

            if f.has_default && !f.default_string && !f.target && f.scalar != "bool" {
                decimal, ok := proto_decimal_default(f.default_value);
                if f.scalar == "float" || f.scalar == "double" decimal = proto_whole_point(decimal);

                if ok f.default_value = decimal;
                else proto_schema_fail(s, f.token, "invalid numeric default");
            }

            f.wire_kind = proto_field_kind(f);
            if node.synthetic && f.number == 1 && (f.target || f.scalar == "float" || f.scalar == "double" || f.scalar == "bytes") proto_schema_fail(s, f.token, "invalid map key type");
            if f.explicit_packed && (!f.repeated || !proto_packable(f)) proto_schema_fail(s, f.token, "packed applies only to repeated scalar or enum fields");

            if f.oneof.count {

                for other: node.fields {
                    if other == f break;
                    if other.oneof == f.oneof && proto_oneof_tag(proto_oneof_name(other.name),, temp) == proto_oneof_tag(f.jai,, temp) proto_schema_fail(s, f.token, "duplicate oneof tag after Jai renaming");
                }
            }
        }
    }

    changed := true;
    while changed {
        changed = false;

        for node: s.nodes {
            if node.has_required || node.kind == .EXTENSION continue;

            for f: node.fields {
                target := f.target;
                if f.map_entry target = f.map_entry;

                if f.required || (target && target.has_required) {
                    node.has_required = true;
                    changed = true;
                    break;
                }
            }
        }
    }

    proto_resolve_extensions(s);
}

// Resolves each extension's extendee and checks its number against the extendee's ranges.
// Extensions of one message share a number space across every file of the schema.
proto_resolve_extensions :: (s: *proto_Schema) {
    taken: proto_symbols.Map(string, *proto_Node);

    for node: s.nodes {
        if node.kind != .EXTENSION continue;

        f := node.fields[0];
        scope := node.package;

        if node.parent scope = node.parent.full;

        f.extendee = proto_find_type(s, scope, f.extendee_name, node.source);

        if !f.extendee {
            proto_schema_fail(s, f.token, proto_schema_format("unknown extendee '%'", f.extendee_name));
            return;
        }

        if f.extendee.kind != .MESSAGE {
            proto_schema_fail(s, f.token, proto_schema_format("extendee '%' is not a message", f.extendee_name));
            return;
        }

        in_range := false;
        for f.extendee.extension_ranges if f.number >= it.first && f.number <= it.last in_range = true;

        if !in_range {
            proto_schema_fail(s, f.token, proto_schema_format("field number % is not in an extension range of '%'", f.number, f.extendee.full));
            return;
        }

        _, added := proto_symbols.entry(*taken, proto_schema_format("%/%", f.extendee.full, f.number));

        if !added {
            proto_schema_fail(s, f.token, "duplicate extension number");
            return;
        }

        array_add(*f.extendee.extensions, node);
    }

    // A message needs extension checks when one of its extensions holds a checked string,
    // directly or in a message that has one. `verifies` is that property for any message.
    changed := true;

    while changed {
        changed = false;

        for node: s.nodes {
            if node.kind != .MESSAGE continue;

            if !node.checks_extensions {
                for e: node.extensions {
                    f := e.fields[0];

                    if f.wire_kind == "STRING" || (proto_is_message(f) && f.target.verifies) {
                        node.checks_extensions = true;
                        changed = true;
                        break;
                    }
                }
            }

            if node.verifies continue;

            found := node.checks_extensions;

            for f: node.fields {
                target := f.target;
                if f.map_entry target = f.map_entry;
                if f.wire_kind == "STRING" || (target && target.kind == .MESSAGE && target.verifies) found = true;
            }

            if found {
                node.verifies = true;
                changed = true;
            }
        }
    }
}

// Variant reserves its layout members and strips one trailing underscore from tags.
proto_oneof_tag :: (name: string) -> string {
    text := name;
    if text.count && text[text.count - 1] == #char "_" text.count -= 1;
    return proto_upper(text);
}

proto_oneof_name :: (name: string) -> string {
    result := proto_jai_name(name);
    reserved :: string.["which", "Which", "payload", "types", "none", "case_count", "case_names", "case_infos", "payload_size", "payload_align"];

    for reserved if result == it {
        result = proto_schema_format("%_", result);
        break;
    }

    if begins_with(result, "case_type_") result = proto_schema_format("%_", result);
    if proto_oneof_tag(result,, temp) == "NONE" result = proto_schema_format("%_", result);

    return result;
}

proto_resolve_services :: (s: *proto_Schema) {
    for service: s.services {
        root_package := service.package;

        for service.package if it == #char "." {
            root_package.count = it_index;
            break;
        }

        for proto_RESERVED_API {
            if root_package == it || (!service.package.count && service.name == it) proto_schema_fail(s, service.token, "service namespace is reserved by the Schema module API");
        }

        packages: [..] string;
        for s.nodes array_add(*packages, it.package);
        for s.services array_add(*packages, it.package);

        for package: packages {
            current := package;
            while current.count {
                renamed := proto_qualified_jai(current,, temp);
                if current == service.full || renamed == service.jai proto_schema_fail(s, service.token, "package and service have the same name");

                last: s64 = -1;
                for current if it == #char "." last = it_index;
                if last < 0 break;

                current.count = last;
            }
        }

        if proto_symbols.find(*s.names, service.full) || proto_symbols.find(*s.jai_names, service.jai) proto_schema_fail(s, service.token, "service and type have the same name");

        for other: s.services {
            if other == service break;
            if other.full == service.full || other.jai == service.jai proto_schema_fail(s, service.token, "duplicate service name after Jai renaming");
        }

        names: [..] string;

        array_add(*names, "Handlers");
        array_add(*names, "register");
        array_add(*names, "state");
        array_add(*names, "options");

        for *method: service.methods {
            for suffix: string.["", "_Client", "_Server", "_open", "_call", "_serve"] {
                name := proto_schema_format("%%", method.jai, suffix);
                for names if it == name proto_schema_fail(s, method.token, "duplicate generated service member name");
                array_add(*names, name);
            }

            method.input = proto_find_type(s, service.package, method.input_name, service.source);
            method.output = proto_find_type(s, service.package, method.output_name, service.source);
            if !method.input || !method.output proto_schema_fail(s, method.token, "unknown RPC input or output message");
            else if method.input.kind != .MESSAGE || method.output.kind != .MESSAGE proto_schema_fail(s, method.token, "RPC endpoints must be messages");
        }
    }
}

// The members a generated service's client and server structs have besides its methods'.
proto_CALL_MEMBERS :: string.["call", "send", "receive", "cancelled", "deadline", "metadata", "received_compressed", "peer_address", "set_initial_metadata", "close_send", "finish", "cancel", "close"];

// The parameters and locals of the generated procedures.
proto_LOCAL_NAMES :: string.["a", "app", "b", "c", "call", "channel", "client", "data", "entry", "field", "final", "found", "handlers", "invoke", "item", "key", "kind", "n", "number", "ok", "old", "old_extra", "options", "other", "other_key", "p", "previous", "r", "raw", "request", "response", "self", "slot", "state", "status", "tag", "typed", "v", "value", "w", "wire"];

// How generated code refers to each type and extension. A member of a message, package or
// service, or a parameter or local of a generated procedure, can hide the first part of a dotted
// name where it is used, so such a name goes through a file-scope alias, which no schema name can hide: user names never keep the `proto_` prefix.
proto_name_references :: (s: *proto_Schema) {
    members: proto_symbols.Map(string, bool);
    packages: [..] string;

    for name: proto_LOCAL_NAMES proto_symbols.insert(*members, name, true);

    for node: s.nodes {
        if node.synthetic continue;
        if node.parent || node.package.count proto_symbols.insert(*members, proto_jai_name(node.name), true);
        if node.oneofs.count proto_symbols.insert(*members, "none", true);
        for name: node.oneofs proto_symbols.insert(*members, proto_jai_name(name), true);
        for f: node.fields proto_symbols.insert(*members, ifx f.oneof.count then proto_oneof_name(f.name) else proto_jai_name(f.name), true);

        array_add(*packages, node.package);
    }

    if s.options.grpc for service: s.services {
        array_add(*packages, service.package);
        if service.package.count proto_symbols.insert(*members, proto_jai_name(service.name), true);

        for name: string.["Handlers", "register"] proto_symbols.insert(*members, name, true);
        for name: proto_CALL_MEMBERS proto_symbols.insert(*members, name, true);

        for method: service.methods {
            for suffix: string.["", "_Client", "_Server", "_open", "_call", "_serve"] proto_symbols.insert(*members, proto_schema_format("%%", method.jai, suffix), true);
        }
    }

    for package: packages {
        for split(package, ".") if it_index proto_symbols.insert(*members, proto_jai_name(it), true);
    }

    for node: s.nodes {
        node.ref = node.jai;
        if node.synthetic continue;

        first := node.jai;

        for node.jai if it == #char "." {
            first.count = it_index;
            break;
        }

        if proto_symbols.find(*members, first) node.ref = proto_schema_format("proto_type_%", it_index);
    }
}

proto_RESERVED_API :: string.["Map_Mode", "Generate_Options", "Schema_Error", "protobuf_generate", "PATH", "TEXT", "DIR", "IMPORT_PATHS", "MAP", "MAP_MODULE", "MAP_TYPE", "MAP_INSERT", "MAP_DEINIT", "STRIP_ENUM_PREFIX", "GRPC", "proto_registry", "proto_text_registry"];
