#scope_module
#load "generator-native-type-policy.jai";
#load "generator-macro-groups.jai";
#load "generator-value-conventions.jai";
#load "generator-member-enums.jai";
#load "generator-member-aliases.jai";
#import "Basic";
GR_String :: #import "String";
GR_File :: #import "File";
GR_Table :: #import "Hash_Table";
GR_Sort :: #import "Sort";

gr_run :: (generator: *Generator, options: Generate_Bindings_Options) -> bool {
    if !generator {
        log_error("Bindings_Generator: run requires a Generator\n");
        return false;
    }

    owner := context._bindings_generator_session;
    if !owner || !owner.live || owner.generator != generator {
        owner = New(Generator_Session.Session);
        owner.* = Generator_Session.open(generator, TARGET_OS);
        owner.lifecycle_owned = true;
    }

    active := Generator_Session.new_owned(owner, Generate_Bindings_Options);
    active.* = options;
    Generator_Session.activate(generator, active, owner);

    if owner.target_os != TARGET_OS || owner.failed {
        gm_input_error("run requires a matching usable canonical Session");
        return false;
    }

    // The retained options record is stable. Callback/data pointers and option
    // collection storage remain caller-owned; the exact native receipt below
    // owns independent copies of every string used by subsequent evaluation.
    libraries_ok := gr_load_libraries(generator, owner, active);
    if !libraries_ok return false;

    input := gr_parse_input(owner, active);
    if !input || !gr_parse(generator, owner, input) return false;

    captured := context;

    clang_visitChildren(clang_getTranslationUnitCursor(generator.translation_unit), handle_toplevel_cursors, *captured);
    for declaration: generator.global_scope.members visit_declarations(gr_prepare_declaration, null, declaration);

    gm_drop_restated_declarations(generator);
    gr_member_aliases(generator, owner);
    if !gr_member_overlays(generator, owner, active) return false;

    ii_declare_identifiers(generator, owner, input);
    gr_macros(generator, owner, active);
    binding_release_evaluation_probe();
    // Generic child preparation and grouping both change enumerator names.
    // Finalize every represented enum only after those stages, before visitors.
    for declaration: generator.global_scope.members visit_declarations(gr_prepare_enum_names, null, declaration);

    gr_merge_namespaces(*generator.global_scope.members, owner);

    gr_bind_referenced_types(generator, active.bind_referenced_system_types);

    if active.optional_argument {
        for declaration: generator.global_scope.members visit_declarations(gr_default_optional_arguments, null, declaration);
    }

    if active.visitor_with_data {
        for declaration: generator.global_scope.members visit_declarations(active.visitor_with_data, active.visitor_data, declaration);
    }

    if active.visitor {
        for declaration: generator.global_scope.members visit_declarations(active.visitor, declaration);
    }

    fm_visit_macros(generator, active);

    // After the visitors, which may mark an enum as flags.
    for declaration: generator.global_scope.members visit_declarations(gr_prepare_flags, owner, declaration);

    for declaration: generator.global_scope.members visit_declarations(omit_unnecessary_typedefs_and_macros, null, declaration);

    for declaration: generator.global_scope.members {
        path: [..] *Declaration;

        defer array_free(path);

        if !gr_namespace_acyclic(declaration, *path) {
            log_error("Bindings_Generator: cyclic or excessive output namespace graph\n");
            return false;
        }
    }

    gr_final_view(generator, owner, active);

    // Unsupported later model diagnostics do not redefine the native
    // preparation result, and teardown belongs to the separate lifecycle API.
    return true;
}

// What the references of the written declarations need: with `bind_referenced_system_types`, the system
// declarations they name; always, an opaque record for each tag that no header declares by itself, such as
// `struct T *p` where `T` appears nowhere else.
Reach_State :: struct {
    generator: *Generator;
    bind_system: bool;
    declared: GR_Table.Table(*Declaration, bool);
    undeclared: [..] *Declaration;
}

gr_bind_referenced_types :: (generator: *Generator, bind_system: bool) {
    state: Reach_State;

    state.generator = generator;
    state.bind_system = bind_system;

    defer GR_Table.deinit(*state.declared);
    defer array_free(state.undeclared);

    for declaration: generator.global_scope.members {
        if declaration gr_note_declared(*state, declaration);
    }

    for declaration: generator.global_scope.members {
        if !declaration || (declaration.decl_flags & .OMIT_FROM_OUTPUT) != 0 continue;
        gr_reach_declaration(*state, declaration);
    }

    owner := gm_current_session();
    for record: state.undeclared Generator_Session.append_owned(owner, *generator.global_scope.members, record);
}

gr_note_declared :: (state: *Reach_State, declaration: *Declaration) {
    GR_Table.table_set(*state.declared, declaration, true);

    if declaration.kind == .STRUCT {
        for member: (cast(*Struct) declaration).declarations if member gr_note_declared(state, member);
    }
}

gr_reach_declaration :: (state: *Reach_State, declaration: *Declaration) {
    if declaration.type gr_reach_type(state, declaration.type);

    if declaration.kind == .STRUCT {
        for member: (cast(*Struct) declaration).declarations if member gr_reach_declaration(state, member);
    }
}

gr_reach_type :: (state: *Reach_State, type: *CType) {
    if type.pointer_to gr_reach_type(state, type.pointer_to);
    if type.array_element_type gr_reach_type(state, type.array_element_type);

    if type.type_of_function {
        if type.type_of_function.return_type gr_reach_type(state, type.type_of_function.return_type);
        for argument: type.type_of_function.arguments if argument && argument.type gr_reach_type(state, argument.type);
    }

    // A `va_list` is a compiler builtin with no declaration to bind; the module that uses it spells it.
    if type.type_of_typedef && !gm_va_list(type) gr_bind_system_declaration(state, type.type_of_typedef);
    if type.type_of_enum gr_bind_system_declaration(state, type.type_of_enum);

    record := type.type_of_struct;
    if !record return;

    // The generator's own stand-ins, such as the block record, are written by the module that uses them.
    synthesized := record.location.line == 0;

    if !synthesized && !GR_Table.table_contains(*state.declared, record) {
        GR_Table.table_set(*state.declared, record, true);
        array_add(*state.undeclared, record);
    }

    gr_bind_system_declaration(state, record);
}

gr_bind_system_declaration :: (state: *Reach_State, declaration: *Declaration) {
    if !state.bind_system || (declaration.decl_flags & .FROM_SYSTEM_HEADER) == 0 || (declaration.decl_flags & .OMIT_FROM_OUTPUT) == 0 return;

    declaration.decl_flags &= ~ .OMIT_FROM_OUTPUT;
    gr_reach_declaration(state, declaration);
}

gr_prepare_declaration :: (declaration: *Declaration, _parent: *Declaration, _data: *void) -> Declaration_Visit_Result {
    options := gm_active_options();
    owner := gm_current_session();

    if !declaration || !options || !owner return .STOP;

    name := declaration.name;

    // An Objective-C method is written under its whole selector, as in `setValue_forKey` for `setValue:forKey:`.
    if declaration.kind == .FUNCTION {
        type := (cast(*Function) declaration).type;
        if type && type.type_of_function && type.type_of_function.flags & (.OBJC_METHOD | .OBJC_CLASS_METHOD) name = gm_objc_method_name(name);
    }

    declaration.output_name = Generator_Session.copy_text(owner, avoid_reserved_names(stripped_name(name)));
    if declaration.kind == .NAMESPACE {
        declaration.decl_flags |= options.default_namespace_flags;
        namespace := cast(*Namespace) declaration;
        for name: options.flatten_namespaces if name == namespace.name || name == namespace.output_name namespace.flags |= .FLATTEN;
        // The names the prefix completes are the C library's, which are at file scope.
        for options.namespace_prefixes if it[0] == namespace.name namespace.flags |= .FLATTEN;
    }

    if declaration.kind == .FUNCTION {
        function := cast(*Function) declaration;
        // A static function has no symbol: its wrapper's name is the one to bind to.
        if options.static_wrapper_prefix && function.storage_class == .Static function.foreign_name = Generator_Session.copy_text(owner, tprint("%1%2", options.static_wrapper_prefix, function.name));

        fix_macos_foreign_name(*function.foreign_name);
        if !function.library function.library = find_lib_for_foreign_name(function.foreign_name);

        check_if_foreign_function_should_be_omitted(function);
    }

    if declaration.kind == .ENUM {
        enumeration := cast(*Enum) declaration;
        if options.alias_original_enum_names enumeration.flags |= .ALIAS_ORIGINAL_NAMES;
        if options.mimic_spacing_flags & .ENUM enumeration.flags |= .MIMIC_SPACING;
    }

    return .RECURSE;
}

// Gives a function's trailing optional pointer arguments the default `null`: an argument takes it when the caller says
// it is optional, it is a pointer and has no default yet, and every argument after it takes it too.
gr_default_optional_arguments :: (declaration: *Declaration, _parent: *Declaration, _data: *void) -> Declaration_Visit_Result {
    if declaration.kind != .FUNCTION || !declaration.type || !declaration.type.type_of_function return .RECURSE;

    options := gm_active_options();
    arguments := declaration.type.type_of_function.arguments;

    index := arguments.count - 1;

    while index >= 0 {
        argument := arguments[index];
        if !argument || !argument.name.count return .RECURSE;

        if !argument.expression {
            underlying := find_underlying_type(argument.type);
            is_pointer := underlying && underlying.pointer_to && !(underlying.flags & .REFERENCE);
            if !is_pointer || !options.optional_argument(declaration, argument, options.optional_argument_data) return .RECURSE;

            argument.expression = cast(*Expression) create_null_literal();
        }

        index -= 1;
    }

    return .RECURSE;
}

gr_prepare_enum_names :: (declaration: *Declaration, _parent: *Declaration, _data: *void) -> Declaration_Visit_Result {
    if declaration.kind == .ENUM {
        enumeration := cast(*Enum) declaration;

        options := gm_active_options();

        if options && options.bit_enums_are_flags gr_infer_flag_enum(enumeration);

        // A value drops the enum's own name, then the prefix the values share.
        for value: enumeration.enumerates {
            if !value || (value.decl_flags & .OMIT_FROM_OUTPUT) != 0 continue;

            shortened := get_enum_value_name(enumeration, value.name);
            if !shortened.count value.decl_flags |= .OMIT_FROM_OUTPUT;
            else value.output_name = shortened;
        }

        compute_enum_names(enumeration);
    }

    return .RECURSE;
}

gr_prepare_flags :: (declaration: *Declaration, _parent: *Declaration, data: *void) -> Declaration_Visit_Result {
    if declaration.kind == .ENUM gr_unsigned_flags(gp_current_generator(), cast(*Generator_Session.Session) data, cast(*Enum) declaration);

    return .RECURSE;
}

gr_load_libraries :: (generator: *Generator, owner: *Generator_Session.Session, options: *Generate_Bindings_Options) -> bool {
    ok := true;

    for system: 0..1 {
        records := ifx system == 0 then options.libraries else options.system_libraries;
        paths := ifx system == 0 then options.library_search_paths else options.system_library_search_paths;

        if records.count < 0 || (records.count > 0 && !records.data) || !gm_lifecycle_arguments_valid(paths) {
            gm_input_error("malformed library configuration");
            ok = false;
            continue;
        }

        for record: records {
            if !gm_lifecycle_arguments_valid(string.[record.identifier, record.filename]) {
                ok = false;
                continue;
            }

            library := os_load_library(paths, record.identifier, record.filename, system != 0,
                                       options.static_library_suffix, options.shared_library_suffix);
            if !library ok = false;
            else Generator_Session.append_owned(owner, *generator.libraries, library);
        }
    }

    return ok;
}

gr_macro_group :: (declaration: *Declaration, options: *Generate_Bindings_Options) -> string {
    if options.convert_macro_value_to_enum_callback {
        name := options.convert_macro_value_to_enum_callback(declaration);
        if name return name;
    }

    for prefix: options.generate_enums_from_macros_with_prefixes {
        if prefix && GR_String.begins_with(declaration.name, prefix) {
            name := prefix;
            while name.count > 0 && name[name.count - 1] == #char "_" name.count -= 1;
            return name;
        }
    }

    return "";
}

// Writes the enum of `entry`, an integer typedef that `typedef_enums_from_macros` names or that the conventions of
// `infer_integer_enums` found, in place of the typedef.
gr_write_typedef_enum :: (generator: *Generator, owner: *Generator_Session.Session, entry: Typedef_Macro_Enum) {
    for alias: entry.aliases Generator_Session.append_owned(owner, *generator.enum_value_aliases, alias);

    if entry.existing return;

    // The typedef names the bits of a C enum: it is that enum, as flags.
    if entry.bits {
        entry.bits.flags |= .IS_ENUM_FLAGS;
        entry.typedef.type = gm_enum_identifier_type(entry.bits);
        return;
    }

    if !entry.members.count return;

    enumeration: *Enum;

    group := Inferred_Macro_Group.{ values = entry.values };

    if entry.typedef {
        enumeration, _ = find_or_create_enum_for_macro(entry.typedef.name, entry.typedef);
        if !enumeration return;

        enumeration.output_name = entry.typedef.output_name;
        enumeration.type = gm_underlying(entry.typedef.type);
        entry.typedef.decl_flags |= .OMIT_FROM_OUTPUT;
    } else {
        // The headers declare no typedef: the enum takes the rule's name and the integer type that holds its values.
        enumeration, _ = find_or_create_enum_for_macro(entry.name, entry.members[0]);
        if !enumeration return;

        enumeration.output_name = Generator_Session.copy_text(owner, entry.name);
        enumeration.type = ifx gr_group_has_negative(*group) then generator.type_def_s32 else generator.type_def_u32;
        if entry.type enumeration.type = entry.type;
    }

    if gr_group_is_flags(*group, gr_named_for_flags(enumeration.output_name)) enumeration.flags |= .IS_ENUM_FLAGS;

    enumeration.flags |= .ALIAS_ORIGINAL_NAMES;

    for declaration: entry.members {
        member := Generator_Session.new_owned(owner, Declaration);
        member.* = declaration.*;
        member.kind = .DECLARATION;
        member.type = gm_enum_identifier_type(enumeration);
        member.parent = cast(*Declaration) enumeration;
        member.output_name = Generator_Session.copy_text(owner, get_enum_value_name(enumeration, declaration.name));
        Generator_Session.append_owned(owner, *enumeration.enumerates, member);
    }

    // The members that stand for the enum take it as their type.
    for entry.users it.type = gm_enum_identifier_type(enumeration);
}

gr_macros :: (generator: *Generator, owner: *Generator_Session.Session, options: *Generate_Bindings_Options) {
    // Before the macros are evaluated, when their tokens can still be read.
    restating := gr_enum_restating_macros(generator, owner, options);

    defer GR_Table.deinit(*restating);

    groups := gr_infer_macro_groups(generator, options, *restating);

    defer gr_free_macro_groups(groups);

    typedef_enums := gr_typedef_macro_enums(generator, options, groups, *restating);

    defer gr_free_typedef_macro_enums(typedef_enums);

    retained := 0;
    count := generator.global_scope.members.count;

    for index: 0..count - 1 {
        declaration := generator.global_scope.members[index];
        keep := true;

        if declaration.kind == .MACRO_DEFINITION {
            if declaration.macro_value_result == .NEEDS_CHECKING check_macro_value(declaration);

            if declaration.macro_value_result == .DISCARD keep = false;
            else if declaration.macro_value_result == .KEEP {
                automatic_unwrap := false;

                for prefix: options.macro_prefixes_to_unwrap {
                    if GR_String.begins_with(declaration.name, prefix) {
                        declaration.should_unwrap = true;
                        declaration.decl_flags |= .OMIT_FROM_OUTPUT;
                        automatic_unwrap = true;
                    }
                }

                group := gr_macro_group(declaration, options);
                inferred := ifx group.count == 0 then gr_group_of_macro(groups, declaration) else null;

                if inferred {
                    group = inferred.prefix;
                    group.count -= 1;
                }

                if group {
                    enumeration, is_new := find_or_create_enum_for_macro(group, declaration);
                    if enumeration {
                        if is_new enumeration.output_name = Generator_Session.copy_text(owner, avoid_reserved_names(stripped_name(enumeration.name)));

                        if inferred && is_new {
                            if gr_group_is_flags(inferred) enumeration.flags |= .IS_ENUM_FLAGS;
                            enumeration.type = ifx gr_group_has_negative(inferred) then generator.type_def_s32 else generator.type_def_u32;
                        }

                        if options.alias_original_enum_names enumeration.flags |= .ALIAS_ORIGINAL_NAMES;
                        if options.mimic_spacing_flags & .ENUM enumeration.flags |= .MIMIC_SPACING;

                        member := Generator_Session.new_owned(owner, Declaration);
                        member.* = declaration.*;
                        member.kind = .DECLARATION;
                        // Group membership is nominal. Native expression validation
                        // does not choose or widen the enum's underlying CType.
                        member.type = gm_enum_identifier_type(enumeration);
                        if automatic_unwrap member.decl_flags &= ~Declaration_Flags.OMIT_FROM_OUTPUT;

                        member.parent = cast(*Declaration) enumeration;
                        member.output_name = Generator_Session.copy_text(owner, get_enum_value_name(enumeration, declaration.name));
                        Generator_Session.append_owned(owner, *enumeration.enumerates, member);

                        // A macro of an inferred group stays a constant under its C name beside the enum, and other macros keep naming that constant.
                        if !inferred {
                            GM_Table.table_add(*generator.macros_converted_to_enum_values, declaration.name, enumeration);
                            keep = false;
                        }
                    }
                }
            }
        }

        if keep {
            generator.global_scope.members[retained] = declaration;
            retained += 1;
        }
    }

    generator.global_scope.members.count = retained;

    for entry: typedef_enums gr_write_typedef_enum(generator, owner, entry);

    for enumeration: generator.enum_macros {
        if !array_find(generator.global_scope.members, cast(*Declaration) enumeration) {
            Generator_Session.append_owned(owner, *generator.global_scope.members, cast(*Declaration) enumeration);
        }
    }
}

gr_merge_namespaces :: (members: *[..] *Declaration, owner: *Generator_Session.Session) {
    retained := 0;
    count := members.count;

    for index: 0..count - 1 {
        declaration := members.data[index];
        merged := false;

        if declaration.kind == .NAMESPACE && !(declaration.decl_flags & .OMIT_FROM_OUTPUT) {
            namespace := cast(*Namespace) declaration;

            for previous_index: 0..retained - 1 {
                previous := members.data[previous_index];
                if previous.kind != .NAMESPACE || previous.output_name != namespace.output_name || (previous.decl_flags & .OMIT_FROM_OUTPUT) != 0 continue;

                destination := cast(*Namespace) previous;

                for child: namespace.declarations {
                    if array_find(destination.declarations, child) continue;
                    // Merge the visible collection while retaining native
                    // source ancestry used by C++ qualification/bridges.
                    Generator_Session.append_owned(owner, *destination.declarations, child);
                }

                gr_merge_namespaces(*destination.declarations, owner);
                merged = true;
                break;
            }

            if !merged gr_merge_namespaces(*namespace.declarations, owner);
        }

        if !merged {
            members.data[retained] = declaration;
            retained += 1;
        }
    }

    members.count = retained;
}

// Visitors may rewire namespace members; the final view needs a finite tree.
gr_namespace_acyclic :: (declaration: *Declaration, path: *[..] *Declaration) -> bool {
    if !declaration || declaration.kind != .NAMESPACE return true;
    if path.count >= 128 || array_find(path.*, declaration) return false;

    array_add(path, declaration);

    defer path.count -= 1;

    for child: (cast(*Namespace) declaration).declarations if !gr_namespace_acyclic(child, path) return false;

    return true;
}

gr_namespace_visible :: (declaration: *Declaration, options: *Generate_Bindings_Options) -> bool {
    if !declaration return false;
    if declaration.kind != .NAMESPACE return (declaration.decl_flags & .OMIT_FROM_OUTPUT) == 0;

    namespace := cast(*Namespace) declaration;
    any := false;

    for child: namespace.declarations if gr_namespace_visible(child, options) any = true;

    namespace.flags &= ~Namespace.Flags.IS_EMPTY;
    if !any namespace.flags |= .IS_EMPTY;

    return any && (declaration.decl_flags & .OMIT_FROM_OUTPUT) == 0;
}

gr_flatten :: (members: [] *Declaration, output: *[..] *Declaration, options: *Generate_Bindings_Options) {
    for declaration: members {
        if !gr_namespace_visible(declaration, options) continue;

        if declaration.kind == .NAMESPACE {
            namespace := cast(*Namespace) declaration;
            if namespace.flags & .FLATTEN {
                gr_flatten(namespace.declarations, output, options);
                continue;
            }
        }

        if !options.omit_global_declarations || declaration.parent != null || declaration.kind == .NAMESPACE {
            if !array_find(output.*, declaration) array_add(output, declaration);
        }
    }
}

gr_final_view :: (generator: *Generator, owner: *Generator_Session.Session, options: *Generate_Bindings_Options) {
    // Printing/tooling can grow its separate queue. The final view therefore
    // owns an independent stable allocation in the SAME model ledger.
    generator.declarations_for_global_scope.count = 0;
    view: [..] *Declaration;

    defer array_free(view);
    gr_flatten(generator.global_scope.members, *view, options);
    generator.flattened_global_scope_members = Generator_Session.copy_array(owner, view);
}

// Retain the exact strings passed to the native parser. These allocations share
// the canonical model ledger and are released by its existing lifecycle.
gr_parse_input :: (owner: *Generator_Session.Session, options: *Generate_Bindings_Options) -> *Generator_Session.Parse_Input {
    if !gm_lifecycle_arguments_valid(options.source_files) ||
       !gm_lifecycle_arguments_valid(options.include_paths) ||
       !gm_lifecycle_arguments_valid(options.system_include_paths) ||
       !gm_lifecycle_arguments_valid(options.extra_clang_arguments) return null;

    if options.source_files.count == 0 {
        gm_input_error("generator requires at least one source input");
        return null;
    }

    if options.include_paths.count > 0x3ffffffe || options.system_include_paths.count > 0x3ffffffe ||
       options.include_paths.count * 2 + options.system_include_paths.count * 2 + options.extra_clang_arguments.count > 0x7ffffffb {
        gm_input_error("generator parse arguments exceed native bounds");
        return null;
    }

    triple := gm_lifecycle_target(options.*);
    if !triple {
        gm_input_error("generator has no default target for the requested OS/CPU; pass -target <triple> in extra_clang_arguments");
        return null;
    }

    arguments: [..] string;

    defer array_free(arguments);
    array_add(*arguments, "-target");
    array_add(*arguments, triple);
    if options.try_to_preserve_comments array_add(*arguments, "-fparse-all-comments");

    for path: options.include_paths {
        array_add(*arguments, "-I");
        array_add(*arguments, path);
    }

    for path: options.system_include_paths {
        array_add(*arguments, "-isystem");
        array_add(*arguments, path);
    }

    array_add(*arguments, ..options.extra_clang_arguments);

    if arguments.count > 0x7fffffff {
        gm_input_error("generator parse arguments exceed native bounds");
        return null;
    }

    input := Generator_Session.new_owned(owner, Generator_Session.Parse_Input);
    input.arguments = Generator_Session.copy_array(owner, arguments);
    for *argument: input.arguments argument.* = Generator_Session.copy_text(owner, argument.*);

    input.filename = Generator_Session.copy_text(owner, options.source_files[0]);
    if !input.filename {
        gm_input_error("generator source filename is empty");
        return null;
    }

    overlay: Generator_Session.Source_Overlay;

    if options.source_files.count == 1 {
        contents, ok := GR_File.read_entire_file(input.filename);

        defer free(contents);

        if !ok {
            gm_input_error("generator could not read the source input");
            return null;
        }

        overlay.contents = Generator_Session.copy_text(owner, contents);
    } else {
        combined: String_Builder;
        sources: [..] string;

        defer free_buffers(*combined);
        defer array_free(sources);

        for source: options.source_files {
            absolute, ok := GR_File.get_absolute_path(source);

            defer free(absolute);

            if !ok || !absolute {
                gm_input_error("generator could not resolve an aggregate source input");
                return null;
            }

            for byte: absolute if byte == 0 || byte == #char "\n" || byte == #char "\r" || byte == #char "\"" {
                gm_input_error("generator aggregate include path is unrepresentable");
                return null;
            }

            print_to_builder(*combined, "#include \"%\"\n", absolute);
            array_add(*sources, Generator_Session.copy_text(owner, absolute));
        }

        input.sources = Generator_Session.copy_array(owner, sources);

        if combined.failed {
            gm_input_error("generator aggregate source allocation failed");
            return null;
        }

        text := builder_to_string(*combined);

        defer free(text);
        overlay.contents = Generator_Session.copy_text(owner, text);
        // Clang infers a language from the primary filename when no explicit
        // -x was supplied. Preserve that property of the first source rather
        // than silently converting a .hpp/.cpp aggregate into C.
        extension := ".h";

        for byte, index: input.filename {
            if byte == #char "/" || byte == #char "\\" extension = ".h";
            else if byte == #char "." extension = .{ input.filename.count - index, input.filename.data + index };
        }

        input.filename = Generator_Session.copy_text(owner, tprint("%.__generator_run__%", input.filename, extension));
    }

    overlay.filename = input.filename;
    input.overlays = Generator_Session.copy_array(owner, Generator_Session.Source_Overlay.[overlay]);

    return input;
}

// Parses as the arguments say; with no `-x`, a source that is not valid C but is valid C++ is
// parsed as C++ (the primary file's extension decides first: `.hpp` and `.cpp` are C++ already).
// An explicit `-x` is never overridden. The diagnostics shown are the C parse's.
gr_parse :: (generator: *Generator, owner: *Generator_Session.Session, input: *Generator_Session.Parse_Input) -> bool {
    explicit_language := false;

    for argument: input.arguments {
        if argument == "-x" || (argument.count > 2 && argument[0] == #char "-" && argument[1] == #char "x") explicit_language = true;
    }

    if explicit_language return gr_parse_once(generator, owner, input, true);
    if gr_parse_once(generator, owner, input, false) return true;
    if !gr_reset_parse(generator) return false;

    original := input.arguments;
    cpp: [..] string;

    defer array_free(cpp);
    array_add(*cpp, "-x");
    array_add(*cpp, "c++");
    array_add(*cpp, ..original);

    input.arguments = Generator_Session.copy_array(owner, cpp);
    for *argument: input.arguments argument.* = Generator_Session.copy_text(owner, argument.*);

    if gr_parse_once(generator, owner, input, false) return true;
    if !gr_reset_parse(generator) return false;

    // Neither language accepts it: report the errors of the C parse, the default.
    input.arguments = original;

    return gr_parse_once(generator, owner, input, true);
}

gr_reset_parse :: (generator: *Generator) -> bool {
    if generator.translation_unit clang_disposeTranslationUnit(generator.translation_unit);
    if generator.clang_index clang_disposeIndex(generator.clang_index);

    generator.translation_unit = null;
    generator.clang_index = null;

    return true;
}

gr_parse_once :: (generator: *Generator, owner: *Generator_Session.Session, input: *Generator_Session.Parse_Input, report: bool) -> bool {
    if generator.clang_index || generator.translation_unit {
        gm_input_error("generator parse cannot replace live native resources; deinitialize first");
        return false;
    }

    if input.overlays.count != 1 {
        gm_input_error("generator parse requires its captured primary overlay");
        return false;
    }

    source := input.overlays[0].contents;
    unsaved: CXUnsavedFile;

    #if size_of(type_of(unsaved.Length)) == 4 {
        if source.count > 0xffffffff {
            gm_input_error("generator source length exceeds native bounds");
            return false;
        }
    }

    filename := to_c_string(input.filename);

    defer free(filename);
    arguments: [..] *u8;

    defer array_free(arguments);
    for argument: input.arguments array_add(*arguments, to_c_string(argument));

    defer for argument: arguments free(argument);

    unsaved.Filename = filename;
    unsaved.Contents = source.data;
    unsaved.Length = cast(type_of(unsaved.Length)) source.count;
    generator.clang_index = clang_createIndex(0, 0);
    if !generator.clang_index {
        gm_input_error("generator could not create its native index");
        return false;
    }

    owner.parse_input = input;
    status := clang_parseTranslationUnit2(generator.clang_index, filename, arguments.data, cast(s32) arguments.count,
                                         *unsaved, 1, 1, *generator.translation_unit);
    if status != .Success || !generator.translation_unit {
        gm_input_error("generator native parse failed");
        return false;
    }

    failed := false;
    count := cast(s64) clang_getNumDiagnostics(generator.translation_unit);

    for index: 0..count - 1 {
        diagnostic := clang_getDiagnostic(generator.translation_unit, cast(u32) index);

        defer clang_disposeDiagnostic(diagnostic);
        severity := clang_getDiagnosticSeverity(diagnostic);
        if severity == .Error || severity == .Fatal failed = true;
    }

    // A parse that fails without reporting is retried as the other language, so its diagnostics are not shown; those of
    // a parse that is kept, warnings included, are.
    for index: 0..count - 1 {
        if !report && failed break;

        diagnostic := clang_getDiagnostic(generator.translation_unit, cast(u32) index);

        defer clang_disposeDiagnostic(diagnostic);
        if clang_getDiagnosticSeverity(diagnostic) == .Ignored continue;

        message := clang_formatDiagnostic(diagnostic, clang_defaultDiagnosticDisplayOptions());

        defer clang_disposeString(message);
        log("Bindings_Generator: %\n", to_string(clang_getCString(message)));
    }

    if failed {
        if report gm_input_error("generator source contains native errors");
        return false;
    }

    return true;
}

gr_system_ignored :: (cur: CXCursor, options: *Generate_Bindings_Options) -> bool {
    location := clang_getCursorLocation(cur);
    if clang_Location_isInSystemHeader(location) == 0 return false;

    // A listed source is never a system header, whatever pragma it carries; clang only honours the pragma
    // because the aggregate file includes it, where a lone source would be the main file and exempt.
    owner := gm_current_session();

    if owner && owner.parse_input && owner.parse_input.sources.count > 0 {
        listed: CXFile;

        clang_getExpansionLocation(location, *listed, null, null, null);

        if listed {
            listed_name := clang_getFileName(listed);

            defer clang_disposeString(listed_name);
            // Clang names a file by the first spelling that reached it (a `..` part, a link), so compare real paths.
            canonical, resolved := GR_File.get_absolute_path(to_string(clang_getCString(listed_name)));

            defer free(canonical);
            if resolved for source: owner.parse_input.sources if source == canonical return false;
        }
    }

    spelling := clang_getCursorSpelling(cur);

    defer clang_disposeString(spelling);
    name := to_string(clang_getCString(spelling));
    for included: options.system_types_to_include if name == included return false;

    file: CXFile;

    clang_getExpansionLocation(location, *file, null, null, null);

    if file {
        filename := clang_getFileName(file);

        defer clang_disposeString(filename);
        // The options hold the fragments in lower case and with `/`: paths are compared without regard to case or separator.
        path := GR_String.copy_string(to_string(clang_getCString(filename)));

        defer free(path);
        for byte, index: path if byte >= #char "A" && byte <= #char "Z" path.data[index] = byte + (#char "a" - #char "A");

        #if OS == .WINDOWS {
            for byte, index: path if byte == #char "\\" path.data[index] = #char "/";
        }

        for fragment: options.path_fragments_to_treat_as_non_system_paths {
            if fragment && GR_String.contains(path, fragment) return false;
        }
    }

    return true;
}

gr_toplevel :: (cur: CXCursor, parent: CXCursor) -> CXChildVisitResult {
    generator := gm_active_generator();
    options := gm_active_options();
    owner := gm_current_session();

    if !generator || !options || !owner || owner.failed {
        log_error("Bindings_Generator: top-level traversal requires a live canonical generator/options/Session\n");
        return .Break;
    }

    if cur.kind == .LinkageSpec || cur.kind == .UnexposedDecl return .Recurse;

    objc_class := cur.kind == .ObjCInterfaceDecl || cur.kind == .ObjCProtocolDecl || cur.kind == .ObjCCategoryDecl;
    if gm_cursor_kind(cur) == .NONE && cur.kind != .MacroDefinition && !objc_class return .Continue;

    if gm_defines_restated_member(cur) return .Continue;

    // The canonical macro constructor distinguishes builtin and caller -D
    // definitions. A missing source-file handle alone cannot distinguish them.
    effective_parent := parent;
    while effective_parent.kind == .LinkageSpec || effective_parent.kind == .UnexposedDecl {
        effective_parent = clang_getCursorSemanticParent(effective_parent);
    }

    ignored_system := gr_system_ignored(cur, options);

    // The C++ library's namespace is thousands of templates that no binding declares: a type of it is read when a
    // declaration names it, and `system_types_to_include` reads all of it.
    if cur.kind == .Namespace && gm_in_cpp_library(cur) {
        generator.counts.ignored_system_declarations += 1;
        return .Continue;
    }

    // Retain the ordinary omitted-system model, but do not construct unused
    // extended-floating declarations that this generator cannot represent.
    if ignored_system && gm_ignored_extended_declaration(cur) {
        name := gm_cursor_name(cur);
        log("Bindings_Generator: omitted %: unsupported extended long double in ignored system declaration\n", ifx name then name else "<anonymous>");
        generator.counts.ignored_system_declarations += 1;
        return .Continue;
    }

    declaration := create_declaration(cur, effective_parent, ignore_non_structs = ignored_system);
    if !declaration return ifx owner.failed then .Break else .Continue;

    // A variable of a record the headers never define has no layout to bind; the record's users still can.
    if cur.kind == .VarDecl && declaration.kind == .DECLARATION && declaration.type && !binding_value_type_supported(declaration.type) {
        declaration.decl_flags |= .OMIT_FROM_OUTPUT;
        generator.counts.stripped += 1;
        if options.log_stripped_declarations log("Bindings_Generator: omitted %: incomplete record type\n", declaration.name);
    }

    for existing, index: generator.global_scope.members {
        if existing == declaration return .Continue;
        if !existing || existing.name != declaration.name continue;

        if declaration.kind == .MACRO_DEFINITION && existing.kind == .MACRO_DEFINITION {
            if macro_literals_are_equal(cast(*Literal) existing.expression, cast(*Literal) declaration.expression) return .Continue;

            log_at_cursor(cur, "warning: macro % replaces a differing previous definition\n", declaration.name);
            generator.global_scope.members[index] = declaration;
            gr_mark_system(cur, declaration, options);

            return .Continue;
        }

        if declaration.kind == .FUNCTION && existing.kind == .FUNCTION {
            if functions_are_equivalent(cast(*Function) existing, cast(*Function) declaration) declaration.decl_flags |= .OMIT_FROM_OUTPUT;
        }
    }

    gr_mark_system(cur, declaration, options);
    Generator_Session.append_owned(owner, *generator.global_scope.members, declaration);

    return .Continue;
}

gr_mark_system :: (cur: CXCursor, declaration: *Declaration, options: *Generate_Bindings_Options) {
    if !gr_system_ignored(cur, options) return;
    declaration.decl_flags |= .OMIT_FROM_OUTPUT | .FROM_SYSTEM_HEADER;
    gm_active_generator().counts.ignored_system_declarations += 1;
    if options.log_ignored_system_declarations log_at_cursor(cur, "ignored system declaration %\n", declaration.name);
}
