// Public emission entry points; algorithms and state stay in the shared private implementation.

// Appends the Jai source for the declaration `_decl` to `builder`.
//
// Writes the header comment, then the declaration, which may be a function, struct, enum, typedef, namespace,
// macro, bitfield group or variable. `current_scope` is the scope that names are written relative to.
// `align_declarations` is the name width to pad names to, as returned by `get_name_alignment`.
// `existing_declarations` is used to avoid name clashes, and `explicit_alignment` is an `#align` value to put
// on the declaration. When the declaration cannot be written, an error is logged, `builder.failed` is set and
// nothing is appended.
// Sources: [@kevinw/peel, modules/JoltC/generate.jai:158]
print_declaration_to_builder :: (builder: *String_Builder, _decl: *Declaration, current_scope: *Declaration, flags: Print_Decl_Flags = 0, align_declarations := 0, existing_declarations: *[..] *Declaration = null, explicit_alignment := 0) {
    fragment: String_Builder;

    defer free_buffers(*fragment);
    valid := _decl != null;
    if valid valid = binding_declaration(*fragment, _decl, current_scope, flags, align_declarations, existing_declarations, explicit_alignment);

    if !valid && _decl log_error("Bindings_Generator: cannot write the % `%` (line %, inside `%`)\n", _decl.kind, _decl.name, _decl.location.line, ifx _decl.parent then _decl.parent.name else "");

    commit_type_fragment(builder, *fragment, valid);
}

#scope_module

// Appends the C++ wrapper that gives the function `func` a C-callable name to `builder`.
//
// Sets the function's `output_name` to its parent path, joined with `_`, followed by its own name, and
// `_message` for a function that needs a printf wrapper. The name is then changed to differ from every
// declaration in `existing_declarations`. On an invalid function or an unsupported signature an error is
// logged, `builder.failed` is set and nothing is appended.
append_cpp_wrapper :: (builder: *String_Builder, func: *Function, existing_declarations: *[..] *Declaration) {
    fragment: String_Builder;

    defer free_buffers(*fragment);
    valid := func != null && func.type != null && func.type.type_of_function != null;
    if valid {
        prefix: String_Builder;

        defer free_buffers(*prefix);
        append_parent_path(*prefix, func.parent, null, func.location, "_", true);
        append(*prefix, func.output_name);
        if func.decl_flags & .NEEDS_PRINTF_WRAPPER append(*prefix, "_message");

        repaired := builder_to_string(*prefix);

        binding_store_repaired_name(cast(*Declaration) func, repaired);
        avoid_name_clash(existing_declarations, cast(*Declaration) func, false);
        valid = binding_cpp_bridge(*fragment, func);
    }

    commit_type_fragment(builder, *fragment, valid);
}

// Appends the Jai source for the function `func` to `builder`, and counts it.
//
// `foreign_name` is the symbol name written after `#foreign` when it differs from the output name. Functions
// that need a wrapper for printf-style or adjusted arguments are written as the foreign declaration and the
// wrapper. A virtual function without a library writes nothing. When the function cannot be written, an error
// is logged, `builder.failed` is set and nothing is appended.
print_function :: (builder: *String_Builder, func: *Function, current_scope: *Declaration, foreign_name: string) {
    fragment: String_Builder;

    defer free_buffers(*fragment);
    valid := func != null && func.type != null && func.type.type_of_function != null;
    if valid valid = binding_function(*fragment, func, current_scope, foreign_name);

    if !valid && func log_error("Bindings_Generator: cannot write the function `%`\n", func.name);

    commit_type_fragment(builder, *fragment, valid);
    if valid && builder && !builder.failed gp_current_generator().counts.functions += 1;
}

// Appends the Jai source for the struct `_struct` to `builder`, and counts it.
//
// `existing_declarations` is used to avoid name clashes among generated members. `explicit_alignment`
// replaces the struct's alignment, which is written as `#align` on its first data member. When the output
// name is not a valid identifier or the body cannot be written, an error is logged, `builder.failed` is set
// and nothing is appended.
print_struct :: (builder: *String_Builder, _struct: *Struct, existing_declarations: *[..] *Declaration, explicit_alignment := 0) {
    fragment: String_Builder;

    defer free_buffers(*fragment);
    valid := _struct != null && looks_like_valid_identifier(_struct.output_name);
    if valid {
        print_to_builder(*fragment, "% :: ", _struct.output_name);
        valid = binding_struct_body(*fragment, _struct, existing_declarations, explicit_alignment);
        append(*fragment, "\n");
    }

    commit_type_fragment(builder, *fragment, valid);
    if valid && builder && !builder.failed gp_current_generator().counts.structs += 1;
}

// Appends the Jai source for the namespace `ns` to `builder` as a struct holding its declarations.
//
// Omitted declarations and empty namespaces are skipped. A declaration that should move to the global scope
// is queued in the generator's `declarations_for_global_scope` instead of being written here. When the output
// name is not a valid identifier, no generator is active, a member is null or a member fails, an error is
// logged, `builder.failed` is set and nothing is appended.
print_namespace :: (builder: *String_Builder, ns: *Namespace) {
    entered := BE_Traversal.enter(.DECLARATION_BODY, ns);

    defer if entered BE_Traversal.leave();
    fragment: String_Builder;

    defer free_buffers(*fragment);
    valid := entered && looks_like_valid_identifier(ns.output_name);
    generator := gp_current_generator();

    if !generator valid = false;

    if valid {
        print_to_builder(*fragment, "% :: struct {\n", ns.output_name);
        generator.tab_depth += 1;

        for declaration: ns.declarations {
            if !declaration {
                valid = false;
                break;
            }

            if should_be_omitted(declaration, cast(*Declaration) ns) continue;
            if declaration.kind == .NAMESPACE && (cast(*Namespace) declaration).flags & .IS_EMPTY continue;

            if should_be_moved_to_global_scope(declaration) {
                if !array_find(generator.declarations_for_global_scope, declaration) {
                    session := context._bindings_generator_session;
                    if session Generator_Session.append_owned(session, *generator.declarations_for_global_scope, declaration);
                    else array_add(*generator.declarations_for_global_scope, declaration);
                }

                continue;
            }

            member: String_Builder;

            defer free_buffers(*member);
            print_declaration_to_builder(*member, declaration, cast(*Declaration) ns);

            // A function or variable that cannot be written is left out, as at file scope.
            if member.failed && (declaration.kind == .FUNCTION || declaration.kind == .DECLARATION) {
                log("Bindings_Generator: warning: skipped the % `%` of `%`, which cannot be written\n", declaration.kind, declaration.name, ns.name);
                continue;
            }

            commit_type_fragment(*fragment, *member, !member.failed);

            if fragment.failed {
                valid = false;
                break;
            }
        }

        generator.tab_depth -= 1;
        append_indentation(*fragment);
        append(*fragment, "}\n");
    }

    commit_type_fragment(builder, *fragment, valid);
}

// The vtable record, then (as the options say) the wrappers that call its slots and the `vtable(obj)` accessor.
print_struct_vtable :: (builder: *String_Builder, _struct: *Struct, extra_info: Struct_Extra_Info) {
    if !extra_info.vtable_struct return;

    fragment: String_Builder;
    used: [..] Helper_Name;

    defer free_buffers(*fragment);

    defer {
        for entry: used free(entry.name);
        array_free(used);
    }

    existing := binding_global_declarations(gp_current_generator());

    defer array_free(existing);
    valid := binding_vtable_output(*fragment, _struct, extra_info, existing, *used);

    commit_type_fragment(builder, *fragment, valid);
}
