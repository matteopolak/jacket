#scope_module
#import "Basic";
Binding_Pool :: #import "Pool";

Outer_Logger :: struct {
    outer: #Context;
}

// The `context.logger` of a generation: passes each message to the caller's logger, in the caller's context.
forward_to_outer_logger :: (text: string, data: *void, info: Log_Info) {
    forwarding := cast(*Outer_Logger) data;
    outer := forwarding.outer;

    push_context outer {
        outer.logger(text, outer.logger_data, info);
    }
}

// What `binding_canonical_output` writes: the Jai bindings, the C++ adapters of `generate_bridge`, the C wrappers of
// `generate_static_wrappers` or the C++ unit of `generate_inline_definitions`.
Binding_Output_Kind :: enum {
    JAI;
    CPP_BRIDGE;
    STATIC_WRAPPERS;
    INLINE_DEFINITIONS;
}

binding_canonical_output :: (input: Generate_Bindings_Options, report: bool, kind: Binding_Output_Kind) -> String_Builder, bool {
    result: String_Builder;
    result.allocator = context.allocator;
    state: Binding_Options_Normalization;
    state.options = input;
    defer binding_release_normalized_options(*state);
    if !binding_normalize_options(*state) return result, false;

    model_pool: Binding_Pool.Pool;

    Binding_Pool.set_allocators(*model_pool, context.allocator);
    defer Binding_Pool.release(*model_pool);

    // The model pool dies with this call, so the caller's logger runs in the caller's context: a
    // logger that keeps the message (or grows an array of messages) must not allocate from the pool.
    forwarding := Outer_Logger.{ context };

    push_context,defer_pop;
    push_allocator(Binding_Pool.pool_allocator_proc, *model_pool);
    context.logger = forward_to_outer_logger;
    context.logger_data = *forwarding;
    generator: Generator;

    init_generator(*generator, state.options);
    defer deinit_generator(*generator);

    // Options without sources describe an empty header set (a build script may fill them in only
    // on some targets): the output has no declarations, which is not an error.
    if state.options.source_files.count > 0 && !run_generator(*generator, state.options) return result, false;

    if kind == {
        case .CPP_BRIDGE; binding_emit_canonical_bridge(*result, *generator, *state.options);
        case .STATIC_WRAPPERS; binding_emit_static_wrappers(*result, *generator, *state.options);
        case .INLINE_DEFINITIONS; binding_emit_inline_definitions(*result, *generator, *state.options);
        case; binding_emit_canonical_jai(*result, *generator, *state.options);
    }

    if result.failed {
        free_buffers(*result);
        result.failed = true;
        return result, false;
    }

    if report log("Bindings_Generator: emitted % bytes\n", builder_string_length(*result));

    return result, true;
}

Binding_Output_Frame :: struct {
    declaration: *Declaration;
    next_child: int = -1;
}

binding_walk_output :: (declaration: *Declaration, visitor: #type (declaration: *Declaration, data: *void) -> bool, data: *void) -> bool {
    frames: [..] Binding_Output_Frame;
    active: [..] *Declaration;

    defer array_free(frames);
    defer array_free(active);
    array_add(*frames, Binding_Output_Frame.{ declaration, -1 });

    while frames.count {
        frame := *frames[frames.count - 1];
        node := frame.declaration;

        if !node return false;

        if frame.next_child == -1 {
            if should_be_omitted(node, node.parent) {
                frames.count -= 1;
                continue;
            }

            if array_find(active, node) {
                log_error("Bindings_Generator: cyclic declaration tree cannot be collected\n");
                return false;
            }

            if !visitor(node, data) return false;

            array_add(*active, node);
            frame.next_child = 0;
        }

        children: [] *Declaration;
        if node.kind == .NAMESPACE children = (cast(*Namespace) node).declarations;
        else if node.kind == .STRUCT children = (cast(*Struct) node).declarations;
        if children.count < 0 || (children.count && !children.data) return false;

        if frame.next_child < children.count {
            child := children[frame.next_child];
            frame.next_child += 1;
            array_add(*frames, Binding_Output_Frame.{ child, -1 });
        } else {
            active.count -= 1;
            frames.count -= 1;
        }
    }

    return true;
}

binding_bridge_collect :: (declaration: *Declaration, raw_data: *void) -> bool {
    data := cast(*Bridge_Data) raw_data;

    if declaration.kind == .FUNCTION {
        if declaration.decl_flags & (.PRIVATE | .PROTECTED | .DEPRECATED) || is_operator(declaration) || !declaration.library return true;

        function := cast(*Function) declaration;
        if !function.type || !function.type.type_of_function return false;

        // This workflow adapts C++ linkage. An already-unmangled C export would
        // otherwise produce a same-symbol body calling/interposing itself.
        cursor := gm_declaration_cursor(declaration);
        if clang_Cursor_isNull(cursor) != 0 return true;

        mangling := clang_Cursor_getMangling(cursor);
        spelling := clang_getCursorSpelling(cursor);

        defer clang_disposeString(mangling);
        defer clang_disposeString(spelling);
        native_name := to_string(clang_getCString(mangling));

        fix_macos_foreign_name(*native_name);
        if !native_name || native_name == to_string(clang_getCString(spelling)) return true;

        signature := function.type.type_of_function;
        if signature.flags & (.OBJC_METHOD | .OBJC_CLASS_METHOD) return true;
        if !array_find(data.functions, function) array_add(*data.functions, function);
        if signature.flags & .CONSTRUCTOR data.needs_placement_new = true;

        base := strip_type(signature.return_type, typedefs = true);
        if base && base.type_of_struct && !base.pointer_to && !(base.flags & .REFERENCE) data.needs_placement_new = true;
    }

    return true;
}

binding_emit_canonical_bridge :: (builder: *String_Builder, generator: *Generator, options: *Generate_Bindings_Options) {
    append(builder, options.header);
    data: Bridge_Data;

    defer array_free(data.functions);

    for declaration: generator.flattened_global_scope_members if !binding_walk_output(declaration, binding_bridge_collect, *data) {
        fail_type_emission(builder);
        return;
    }

    if data.needs_placement_new append(builder, "\n#include <new>\n");

    existing: [..] *Declaration;

    defer array_free(existing);

    for function: data.functions {
        append_cpp_wrapper(builder, function, *existing);
        if builder.failed return;
    }

    append(builder, options.footer);
}

binding_static_collect :: (declaration: *Declaration, raw_data: *void) -> bool {
    functions := cast(*[..] *Function) raw_data;

    if declaration.kind != .FUNCTION || declaration.storage_class != .Static || declaration.parent && declaration.parent.kind != .NAMESPACE return true;

    function := cast(*Function) declaration;
    if !function.type || !function.type.type_of_function return false;
    // A variadic function cannot forward its arguments.
    if function.type.type_of_function.flags & .VARIADIC return true;
    if !array_find(functions.*, function) array_add(functions, function);

    return true;
}

// The C wrappers of the functions the headers define `static`: each exports `<prefix><name>` and calls the function.
binding_emit_static_wrappers :: (builder: *String_Builder, generator: *Generator, options: *Generate_Bindings_Options) {
    append(builder, options.header);
    append(builder, "\n");

    functions: [..] *Function;

    defer array_free(functions);

    for declaration: generator.flattened_global_scope_members if !binding_walk_output(declaration, binding_static_collect, *functions) {
        fail_type_emission(builder);
        return;
    }

    for function: functions {
        if !binding_static_wrapper(builder, function, options) return;
    }

    append(builder, options.footer);
}

// Writes `type` as C spells it, with no `::` in front of the names of the global scope.
append_native_c_type :: (builder: *String_Builder, type: CXType, policy: CXPrintingPolicy) {
    // Clang qualifies no name inside an array type, so the element is written by itself and the lengths after it.
    lengths: [..] s64;
    lengths.allocator = temp;
    element := type;

    while element.kind == .ConstantArray || element.kind == .IncompleteArray {
        array_add(*lengths, ifx element.kind == .ConstantArray then clang_getArraySize(element) else -1);
        element = clang_getArrayElementType(element);
    }

    // The lengths of an array of function pointers go inside the element's spelling, so Clang writes the whole type.
    if lengths && clang_getPointeeType(clang_getCanonicalType(element)).kind != .FunctionProto {
        append_native_c_type(builder, element, policy);

        for lengths {
            if it < 0 append(builder, "[]");
            else print_to_builder(builder, "[%]", it);
        }

        return;
    }

    spelling := clang_getFullyQualifiedName(type, policy, 0);

    defer clang_disposeString(spelling);
    text := to_string(clang_getCString(spelling));
    if !text {
        log_error("Bindings_Generator: could not format native C type\n");
        builder.failed = true;
        return;
    }

    append(builder, text);
}

// Writes the C declaration of `declarator`, a name or a function's name and parameters, with the type `type`.
append_native_c_declaration :: (builder: *String_Builder, type: CXType, declarator: string, policy: CXPrintingPolicy) {
    spelled: String_Builder;

    append_native_c_type(*spelled, type, policy);

    if spelled.failed {
        builder.failed = true;
        return;
    }

    text := builder_to_string(*spelled, allocator = temp);
    at := declarator_place(text);
    before := trim_right(slice(text, 0, at));

    append(builder, before);
    if !ends_with(before, "*") && !ends_with(before, "(") append(builder, " ");

    append(builder, declarator);
    append(builder, slice(text, at, text.count - at));
}

// Where the name goes in the C type `text`: after the pointers of the innermost `(*`, else in front of the brackets of an
// array, else at the end.
declarator_place :: (text: string) -> int {
    at := find_index_from_left(text, "(*");

    if at < 0 {
        bracket := find_index_from_left(text, #char "[");
        return ifx bracket < 0 then text.count else bracket;
    }

    // `int (*(*)(int))(char)` holds the name in its second `(*`.
    while starts_with_at(text, at, "(*") {
        at += 2;
        while at < text.count && text[at] != #char "(" && text[at] != #char ")" && text[at] != #char "[" at += 1;
    }

    return at;
}

starts_with_at :: (text: string, at: int, prefix: string) -> bool {
    return at + prefix.count <= text.count && slice(text, at, prefix.count) == prefix;
}

binding_static_wrapper :: (builder: *String_Builder, function: *Function, options: *Generate_Bindings_Options) -> bool {
    cursor := gm_declaration_cursor(cast(*Declaration) function);
    if clang_Cursor_isNull(cursor) != 0 {
        log_error("Bindings_Generator: static function % has no native declaration to wrap\n", function.name);
        builder.failed = true;
        return false;
    }

    native := clang_getCursorType(cursor);
    policy := clang_getCursorPrintingPolicy(cursor);

    defer if policy clang_PrintingPolicy_dispose(policy);

    count := clang_getNumArgTypes(native);
    result := clang_getResultType(native);

    if options.static_wrapper_specifiers print_to_builder(builder, "% ", options.static_wrapper_specifiers);

    // The function's name and parameters, which a result such as `int (*)(int)` goes around.
    declarator: String_Builder;

    defer free_buffers(*declarator);
    if options.static_wrapper_convention print_to_builder(*declarator, "% ", options.static_wrapper_convention);

    print_to_builder(*declarator, "%%(", options.static_wrapper_prefix, function.name);

    if count <= 0 append(*declarator, "void");

    names: [..] string;

    defer {
        for name: names free(name);
        array_free(names);
    }

    for 0..count - 1 {
        // A parameter the header does not name is called `argument<N>`.
        name := clang_Cursor_getArgument(cursor, cast(u32) it);
        spelling := clang_getCursorSpelling(name);

        defer clang_disposeString(spelling);
        text := to_string(clang_getCString(spelling));

        array_add(*names, ifx text then copy_string(text) else sprint("argument%", it));

        if it append(*declarator, ", ");

        append_native_c_declaration(*declarator, clang_getArgType(native, cast(u32) it), names[it], policy);
    }

    append(*declarator, ")");
    append_native_c_declaration(builder, result, builder_to_string(*declarator, allocator = temp), policy);

    append(builder, " { ");
    if !(function.type.type_of_function.return_type.flags & .VOID) append(builder, "return ");

    print_to_builder(builder, "%(", function.name);

    for name, index: names {
        if index append(builder, ", ");
        append(builder, name);
    }

    append(builder, "); }\n");

    return !builder.failed;
}

binding_collect_printed_records :: (declaration: *Declaration, raw_records: *void) -> bool {
    records := cast(*[..] *Struct) raw_records;

    if declaration.kind == .STRUCT {
        record := cast(*Struct) declaration;
        if !array_find(records.*, record) array_add(records, record);
    }

    return true;
}

binding_generated_libraries :: (builder: *String_Builder, generator: *Generator, options: *Generate_Bindings_Options) {
    for library: generator.libraries {
        if !library || !looks_like_valid_identifier(library.identifier) {
            fail_type_emission(builder);
            return;
        }

        print_to_builder(builder, "% :: #library", library.identifier);
        if library.is_system_library append(builder, ",system");
        if !library.is_shared_library append(builder, ",no_dll");
        if library.flags & .LINK_ALWAYS append(builder, ",link_always");

        append(builder, " ");
        path := ifx library.is_system_library then library.full_path else tprint("%%", options.generated_library_path_prefix, library.full_path);

        emit_model_quoted(builder, path);
        append(builder, ";\n");
    }
}

binding_generated_checks :: (builder: *String_Builder, records: [] *Struct) {
    for record: records {
        if !record || !record.type || !record.output_name || record.flags & (.IS_ANON_INLINE_TYPE | .NO_STRUCT_CHECKS) || record.decl_flags & (.OMIT_FROM_CHECKS | .TEMPLATE) continue;
        if record.template_type_params.count > 0 continue;
        if record.type.size < 0 || record.type.alignment < 1 continue;

        // A record declared inside an unnamed record has no path to write: the unnamed one has no name.
        unreachable := false;
        ancestor := record.parent;

        while ancestor {
            if ancestor.kind == .STRUCT && (!ancestor.output_name || (cast(*Struct) ancestor).flags & .IS_ANON_INLINE_TYPE) unreachable = true;
            ancestor = ancestor.parent;
        }

        if unreachable continue;

        name := type_to_string(record.type, null);

        defer free(name);

        if !name {
            fail_type_emission(builder);
            return;
        }

        print_to_builder(builder, "#assert(size_of(%) == %);\n#assert(align_of(%) == %);\n", name, record.type.size, name, record.type.alignment);
        info, _created := find_or_create_extra_info(record.type, cast(*Declaration) record);
        if !info || info == *struct_extra_info_unknown {
            fail_type_emission(builder);
            return;
        }

        for field: info.modified_declarations {
            if !field || (field.kind != .DECLARATION && field.kind != .BITFIELD) || field.storage_class == .Static || field.decl_flags & (.OMIT_FROM_OUTPUT | .OMIT_FROM_CHECKS) continue;
            if field.bit_offset_in_parent < 0 || field.bit_offset_in_parent % 8 != 0 || !field.output_name continue;

            print_to_builder(builder, "#assert(offset_of(%, ", name);
            emit_model_quoted(builder, field.output_name);
            print_to_builder(builder, ") == %);\n", field.bit_offset_in_parent / 8);
        }
    }
}

// One top-level declaration as printed, and which of the records and bitfield units collected so far it brought.
Binding_Section :: struct {
    declaration: *Declaration;
    text: string;
    first_record: int;
    end_record: int;
    first_group: int;
    end_group: int;
}

binding_print_section :: (builder: *String_Builder, sections: *[..] Binding_Section, generator: *Generator, declaration: *Declaration, existing: *[..] *Declaration, records: *[..] *Struct) -> bool {
    section: Binding_Section;
    section.declaration = declaration;
    fragment: String_Builder;

    defer free_buffers(*fragment);
    section.first_record = records.count;
    section.first_group = generator.pending_bitfields.count;
    print_declaration_to_builder(*fragment, declaration, null, .IS_GLOBAL, existing_declarations = existing);

    // A function or variable that cannot be written is left out, and the ones after it are still written.
    // A type cannot be left out: the declarations that name it would not compile.
    if fragment.failed && (declaration.kind == .FUNCTION || declaration.kind == .DECLARATION) {
        log("Bindings_Generator: warning: skipped the % `%`, which cannot be written\n", declaration.kind, declaration.name);
        return true;
    }

    if fragment.failed {
        builder.failed = true;
        return false;
    }

    if !binding_walk_output(declaration, binding_collect_printed_records, records) {
        fail_type_emission(builder);
        return false;
    }

    section.end_record = records.count;
    section.end_group = generator.pending_bitfields.count;
    section.text = builder_to_string(*fragment);
    array_add(sections, section);

    return true;
}

// What follows a section in the same scope: the vtable record, wrappers and accessor of each polymorphic record it
// printed, then the accessors of its bitfield units.
binding_section_helpers :: (builder: *String_Builder, generator: *Generator, section: Binding_Section, records: [] *Struct, existing: [] *Declaration, used: *[..] Helper_Name) {
    for index: section.first_record..section.end_record - 1 {
        record := records[index];

        if !record || !record.type || record.flags & (.IS_VTABLE | .IS_ANON_INLINE_TYPE) || record.decl_flags & .TEMPLATE || record.template_type_params.count > 0 continue;
        if !record.virtual_functions.count && !record.parents.count continue;
        if !looks_like_valid_identifier(record.output_name) continue;

        info, _created := find_or_create_extra_info(record.type, cast(*Declaration) record);
        if !info || info == *struct_extra_info_unknown || !info.vtable_struct continue;

        fragment: String_Builder;

        defer free_buffers(*fragment);
        valid := binding_vtable_output(*fragment, record, info.*, existing, used);

        commit_type_fragment(builder, *fragment, valid);
        if builder.failed return;
    }

    for index: section.first_group..section.end_group - 1 {
        group := generator.pending_bitfields[index];
        scope := cast(*Struct) group.parent;

        while scope && scope.flags & .IS_ANON {
            if !scope.parent || scope.parent.kind != .STRUCT {
                fail_type_emission(builder);
                return;
            }

            scope = cast(*Struct) scope.parent;
        }

        if !scope {
            fail_type_emission(builder);
            return;
        }

        fragment: String_Builder;

        defer free_buffers(*fragment);
        valid := binding_bitfield_accessors(*fragment, group, scope, existing, used);

        commit_type_fragment(builder, *fragment, valid);
        if builder.failed return;
    }
}

// A record member named as its own enum or typedef, `ConfigFlags: ConfigFlags`, gets a `_` after its name:
// `ConfigFlags_: ConfigFlags`. A member named as a record keeps its name, as C code reaches through it
// (`act.__sigaction_u.__sa_handler`) and member aliases lay over it, and so does a member named as some other type.
binding_member_named_as_type :: (declaration: *Declaration, data: *void) -> bool {
    if declaration.kind != .DECLARATION || !declaration.parent || declaration.parent.kind != .STRUCT || !declaration.type return true;

    type := declaration.type;
    named: *Declaration;

    if type.type_of_enum named = type.type_of_enum;
    else if type.type_of_typedef named = type.type_of_typedef;

    if named && named.output_name && named.output_name == declaration.output_name {
        binding_store_repaired_name(declaration, sprint("%_", declaration.output_name));
    }

    return true;
}

binding_emit_canonical_jai :: (builder: *String_Builder, generator: *Generator, options: *Generate_Bindings_Options) {
    if options.will_print_bindings options.will_print_bindings();

    generator.int128_was_written = false;
    generator.limit_was_written = false;

    append(builder, "// Generated by Bindings_Generator.\n");

    if options.add_generator_command {
        args := get_command_line_arguments();

        defer array_free(args);

        if args.count {
            name := args[0];
            for byte, index: args[0] if byte == #char "/" || byte == #char "\\" name = string.{ args[0].count - index - 1, args[0].data + index + 1 };

            append(builder, "// Generator command: ");
            emit_model_quoted(builder, name);
            append(builder, "\n");
        }
    }

    append(builder, options.header);
    existing: [..] *Declaration;
    records: [..] *Struct;
    sections: [..] Binding_Section;

    defer array_free(existing);
    defer array_free(records);

    defer {
        for section: sections free(section.text);
        array_free(sections);
    }

    for declaration: generator.flattened_global_scope_members if !binding_walk_output(declaration, binding_member_named_as_type, null) {
        fail_type_emission(builder);
        return;
    }

    for declaration: generator.flattened_global_scope_members {
        if should_be_omitted(declaration, declaration.parent) continue;

        avoid_name_clash(*existing, declaration);

        if !binding_print_section(builder, *sections, generator, declaration, *existing, *records) return;
    }

    index := 0;
    while index < generator.declarations_for_global_scope.count {
        declaration := generator.declarations_for_global_scope[index];

        index += 1;
        if array_find(existing, declaration) || should_be_omitted(declaration, declaration.parent) continue;

        avoid_name_clash(*existing, declaration, try_parent_prefix = true);

        if !binding_print_section(builder, *sections, generator, declaration, *existing, *records) return;
    }

    // Names are final once every declaration has printed, so the helpers can be checked against all of them.
    used: [..] Helper_Name;

    defer {
        for entry: used free(entry.name);
        array_free(used);
    }

    tables: Procedure_Tables;
    if options.procedure_tables.count pt_read(*tables, sections, generator);

    for section: sections {
        if options.procedure_tables.count && pt_holds(*tables, section.declaration) continue;

        append(builder, section.text);
        binding_section_helpers(builder, generator, section, records, existing, *used);
        if builder.failed return;
    }

    for options.procedure_tables if !pt_write(*tables, builder, it, sections) return;

    binding_function_macros(builder, generator, options, existing);

    append(builder, "\n#scope_file\n");
    if generator.generated_printf_wrapper || generator.int128_was_written append(builder, "#import \"Basic\";\n");
    if generator.limit_was_written append(builder, "#import \"Math\";\n");
    if options.generate_library_declarations binding_generated_libraries(builder, generator, options);
    if options.generate_compile_time_struct_checks binding_generated_checks(builder, records);

    append(builder, options.footer);
}

INLINE_DEFINITIONS_HEAD :: #string CPP

// A function that is not optimized keeps every call and address in it, so the compiler has to write what they name.
#if defined(_MSC_VER) && !defined(__clang__)
#pragma optimize("", off)
#define JAI_KEEPS
#elif defined(__clang__)
#define JAI_KEEPS __attribute__((noinline, optnone))
#else
#define JAI_KEEPS __attribute__((noinline, optimize("O0")))
#endif

namespace {
struct Jai_Place { void *at; };
template <typename T> struct Jai_Bare { using type = T; };
template <typename T> struct Jai_Bare<T &> { using type = T; };
template <typename T> struct Jai_Bare<T &&> { using type = T; };
// As a parameter, an array or a function is a pointer.
template <typename F> struct Jai_Parameter;
template <typename T> struct Jai_Parameter<void(T)> { using type = T; };
template <typename T> JAI_KEEPS typename Jai_Parameter<void(T)>::type jai_value(void *at) {
    using Passed = typename Jai_Parameter<void(T)>::type;
    return static_cast<Passed>(*static_cast<typename Jai_Bare<Passed>::type *>(at));
}

template <typename R, typename... A> struct Jai_Function {
    static JAI_KEEPS void keep(R (*function)(A...)) { R (*volatile kept)(A...) = function; (void) kept; }
};
template <typename C, typename R, typename... A> struct Jai_Method {
    static JAI_KEEPS void keep(R (C::*method)(A...)) { R (C::*volatile kept)(A...) = method; (void) kept; }
    static JAI_KEEPS void keep_const(R (C::*method)(A...) const) { R (C::*volatile kept)(A...) const = method; (void) kept; }
};
}
inline void *operator new(decltype(sizeof(0)), Jai_Place place) noexcept { return place.at; }
inline void operator delete(void *, Jai_Place) noexcept {}

CPP

Inline_Collection :: struct {
    functions: [..] *Function;
    wrapped: [..] *Function; // Called by the module through a wrapper that takes pointers.
}

// The functions a C++ header defines inline that the bindings name.
binding_inline_collect :: (declaration: *Declaration, raw_data: *void) -> bool {
    collection := cast(*Inline_Collection) raw_data;

    if declaration.kind != .FUNCTION return true;

    function := cast(*Function) declaration;
    if !function.type || !function.type.type_of_function return false;

    if gm_needs_value_wrapper(function) && !(function.decl_flags & (.PRIVATE | .PROTECTED)) && !gm_value_wrapper_refusal(function) {
        if !array_find(collection.wrapped, function) array_add(*collection.wrapped, function);
        // The wrapper of a constructor or destructor is its one use.
        if gm_is_header_lifetime_function(function) return true;
    }

    if !(function.type.type_of_function.flags & .INLINE) || function.flags & (.VIRTUAL | .PURE_VIRTUAL) || gm_has_no_definition_to_keep(function) return true;
    if !array_find(collection.functions, function) array_add(*collection.functions, function);

    return true;
}

// The C++ unit that has the library define the functions its headers define inline.
binding_emit_inline_definitions :: (builder: *String_Builder, generator: *Generator, options: *Generate_Bindings_Options) {
    collection: Inline_Collection;

    defer array_free(collection.functions);
    defer array_free(collection.wrapped);

    for declaration: generator.flattened_global_scope_members if !binding_walk_output(declaration, binding_inline_collect, *collection) {
        fail_type_emission(builder);
        return;
    }

    if !collection.functions.count && !collection.wrapped.count return;

    append(builder, options.header);
    append(builder, INLINE_DEFINITIONS_HEAD);
    print_to_builder(builder, "extern JAI_KEEPS void %(void *at);\nJAI_KEEPS void %(void *at) {\n    (void) at;\n", options.inline_definitions_name, options.inline_definitions_name);

    for collection.functions if !binding_inline_definition(builder, it) return;

    append(builder, "}\n");

    if collection.wrapped.count append(builder, VALUE_WRAPPERS_HEAD);
    for collection.wrapped if !binding_value_wrapper_definition(builder, it) return;

    append(builder, options.footer);
}

VALUE_WRAPPERS_HEAD :: #string CPP
#ifdef _WIN32
#define JAI_EXPORT extern "C" __declspec(dllexport)
#else
#define JAI_EXPORT extern "C" __attribute__((visibility("default")))
#endif
CPP

// The wrapper of one function that passes a vector: a value of a class or vector is taken by address, a reference as a
// pointer, and a result of a class or vector is written to the address that comes first.
binding_value_wrapper_definition :: (builder: *String_Builder, function: *Function) -> bool {
    cursor := gm_declaration_cursor(cast(*Declaration) function);
    if clang_Cursor_isNull(cursor) != 0 {
        log_error("Bindings_Generator: function % has no native declaration\n", function.name);
        builder.failed = true;
        return false;
    }

    native := clang_getCursorType(cursor);
    policy := clang_getCursorPrintingPolicy(cursor);

    defer if policy clang_PrintingPolicy_dispose(policy);

    parent := clang_getCursorSemanticParent(cursor);
    count := clang_getNumArgTypes(native);
    constructor := cursor.kind == .Constructor;
    method := cursor.kind == .CXXMethod || cursor.kind == .ConversionFunction;
    destructor := cursor.kind == .Destructor;
    object := constructor || destructor || (method && clang_CXXMethod_isStatic(cursor) == 0);
    result := clang_getResultType(native);
    canonical_result := clang_getCanonicalType(result).kind;
    nothing := constructor || canonical_result == .Void;
    reference := canonical_result == .LValueReference || canonical_result == .RValueReference;
    by_value := !constructor && binding_native_passed_by_address(result);
    symbol := gm_value_wrapper_symbol(function);

    print_to_builder(builder, "namespace {\nusing %_Result = ", symbol);
    append_native_c_type(builder, ifx by_value then clang_getUnqualifiedType(result) else result, policy);
    append(builder, ";\n");

    for 0..count - 1 {
        print_to_builder(builder, "using %_%= ", symbol, it);
        append_native_c_type(builder, clang_getArgType(native, cast(u32) it), policy);
        append(builder, ";\n");
    }

    append(builder, "}\nJAI_EXPORT ");

    if nothing || by_value append(builder, "void ");
    else if reference print_to_builder(builder, "Jai_Bare<%_Result>::type *", symbol);
    else print_to_builder(builder, "%_Result ", symbol);

    print_to_builder(builder, "%(", symbol);
    written := false;

    if by_value {
        print_to_builder(builder, "%_Result *out", symbol);
        written = true;
    }

    if object {
        if written append(builder, ", ");
        written = true;
        append_native_c_type(builder, clang_getCursorType(parent), policy);
        append(builder, " *self");
    }

    for 0..count - 1 {
        if written append(builder, ", ");

        written = true;

        argument := clang_getArgType(native, cast(u32) it);
        kind := clang_getCanonicalType(argument).kind;
        addressed := binding_native_passed_by_address(argument) || kind == .LValueReference || kind == .RValueReference;

        if addressed print_to_builder(builder, "Jai_Bare<%_%>::type *a%", symbol, it, it);
        else print_to_builder(builder, "Jai_Parameter<void(%_%)>::type a%", symbol, it, it);
    }

    append(builder, ") {\n    ");

    if by_value print_to_builder(builder, "::new (Jai_Place{ out }) %_Result(", symbol);
    else if !nothing append(builder, ifx reference then "return &(" else "return ");

    if constructor {
        append(builder, "::new (Jai_Place{ self }) ");
        append_native_c_type(builder, clang_getCursorType(parent), policy);
    } else if destructor {
        append(builder, "using Jai_Class = ");
        append_native_c_type(builder, clang_getCursorType(parent), policy);
        append(builder, ";\n    self->Jai_Class::~Jai_Class");
    } else {
        spelling := clang_getCursorSpelling(cursor);

        defer clang_disposeString(spelling);

        if object append(builder, "self->");
        else append_native_scope(builder, parent);

        append(builder, to_string(clang_getCString(spelling)));
    }

    append(builder, "(");

    for 0..count - 1 {
        if it append(builder, ", ");

        argument := clang_getArgType(native, cast(u32) it);
        kind := clang_getCanonicalType(argument).kind;

        if kind == .RValueReference print_to_builder(builder, "static_cast<%_%>(*a%)", symbol, it, it);
        else if kind == .LValueReference || binding_native_passed_by_address(argument) print_to_builder(builder, "*a%", it);
        else print_to_builder(builder, "a%", it);
    }

    append(builder, ")");
    if by_value || (reference && !nothing) append(builder, ")");

    append(builder, ";\n}\n");

    return !builder.failed;
}

// Whether the C++ type `type` is a class or a vector passed by value.
binding_native_passed_by_address :: (type: CXType) -> bool {
    kind := clang_getCanonicalType(type).kind;

    return kind == .Record || kind == .Vector || kind == .ExtVector;
}

// One statement that uses `function`: a constructor and a destructor have no address, so they are called.
binding_inline_definition :: (builder: *String_Builder, function: *Function) -> bool {
    cursor := gm_declaration_cursor(cast(*Declaration) function);
    if clang_Cursor_isNull(cursor) != 0 {
        log_error("Bindings_Generator: inline function % has no native declaration\n", function.name);
        builder.failed = true;
        return false;
    }

    native := clang_getCursorType(cursor);
    policy := clang_getCursorPrintingPolicy(cursor);

    defer if policy clang_PrintingPolicy_dispose(policy);

    parent := clang_getCursorSemanticParent(cursor);
    count := clang_getNumArgTypes(native);

    if cursor.kind == .Constructor {
        append(builder, "    ::new (Jai_Place{ at }) ");
        append_native_c_type(builder, clang_getCursorType(parent), policy);
        append(builder, "(");

        for 0..count - 1 {
            if it append(builder, ", ");
            append(builder, "jai_value<");
            append_native_c_type(builder, clang_getArgType(native, cast(u32) it), policy);
            append(builder, ">(at)");
        }

        append(builder, ");\n");

        return !builder.failed;
    }

    if cursor.kind == .Destructor {
        append(builder, "    { using Jai_Class = ");
        append_native_c_type(builder, clang_getCursorType(parent), policy);
        append(builder, "; static_cast<Jai_Class *>(at)->Jai_Class::~Jai_Class(); }\n");

        return !builder.failed;
    }

    is_method := (cursor.kind == .CXXMethod || cursor.kind == .ConversionFunction) && clang_CXXMethod_isStatic(cursor) == 0;

    append(builder, ifx is_method then "    Jai_Method<" else "    Jai_Function<");

    if is_method {
        append_native_c_type(builder, clang_getCursorType(parent), policy);
        append(builder, ", ");
    }

    append_native_c_type(builder, clang_getResultType(native), policy);

    for 0..count - 1 {
        append(builder, ", ");
        append_native_c_type(builder, clang_getArgType(native, cast(u32) it), policy);
    }

    append(builder, ifx is_method && clang_CXXMethod_isConst(cursor) != 0 then ">::keep_const(&" else ">::keep(&");
    append_native_scope(builder, parent);

    spelling := clang_getCursorSpelling(cursor);

    defer clang_disposeString(spelling);
    append(builder, to_string(clang_getCString(spelling)));
    append(builder, ");\n");

    return !builder.failed;
}

// The namespaces and classes around a name, as `Outer::Inner::`.
append_native_scope :: (builder: *String_Builder, scope: CXCursor) {
    if scope.kind == .TranslationUnit || clang_Cursor_isNull(scope) != 0 return;

    append_native_scope(builder, clang_getCursorSemanticParent(scope));

    spelling := clang_getCursorSpelling(scope);

    defer clang_disposeString(spelling);
    text := to_string(clang_getCString(spelling));
    // `extern "C++" { ... }` is a scope without a name.
    if (scope.kind == .Namespace || scope.kind == .StructDecl || scope.kind == .ClassDecl || scope.kind == .UnionDecl) && text print_to_builder(builder, "%::", text);
}
