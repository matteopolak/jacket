// What `generate.jai` and `jaibindgen.jai` share: the description of one module (`Module`) and the run of
// Bindings_Generator that writes its declarations (`generate_module`). The file that loads this declares `B`, the
// generator's import, and `BINDINGS_OS`, the system the declarations are for.

// How one module is generated. A path starts with the name of the pin it is in: `lz4/lib/lz4.h`.
Module :: struct @Json(default, deny_unknown_fields) {
    name: string;
    headers: [] string;
    includes: [] string;
    // Searched as system folders: the listed headers include from them, and their own declarations are not bound.
    system_includes: [] string;
    // The folder, within its pin, that `headers` are in.
    folder: string;
    // Headers read before the listed ones, so that they can name the types these declare, found in `system_includes`.
    forced_includes: [] string;
    // The same, when the declarations are for Windows.
    windows_forced_includes: [] string;
    // System types to bind anyway, because a listed header names them.
    system_types: [] string;
    // Passed to clang as `-D` arguments.
    defines: [] string;
    // The `#library` constant every function binds to.
    library: string;
    // Functions with a name prefix that bind to another `#library` constant, as {prefix, constant}.
    prefix_libraries: [][2] string;
    // File-scope text written before the declarations: the `#library` constant and the imports.
    preamble: string;
    // Writes `ptrdiff_t` before the preamble, as wide as a pointer on the CPU the declarations are for, for headers that
    // name the type without declaring it.
    pointer_difference: bool;
    // Text written after `#scope_export`, before the declarations: a `#library` constant that programs name in their own
    // `#foreign` declarations.
    exported: string;
    // Names to leave out, for declarations the headers keep for the library's own build.
    omit: [] string;
    // Names to leave out by prefix.
    omit_prefixes: [] string;
    // The only top-level declarations to write, by name, when the list is not empty: a module that binds a few
    // symbols of headers that declare far more. What they name from elsewhere must resolve where the file is loaded.
    only: [] string;
    // Headers whose declarations another module holds, and this one imports: each declaration from one is left out.
    shared_headers: [] string;
    // Headers whose related integer macros are also written as enums (`Bindings_Generator`'s `infer_macro_enums`).
    infer_macro_enums: [] string;
    // Integer typedefs written as enums of the macros that name their values, as {typedef, macro prefix, header}
    // (`Bindings_Generator`'s `typedef_enums_from_macros`).
    typedef_enums_from_macros: [][3] string;
    // C enums whose values are bits to combine are written as `enum_flags`.
    bit_enums_are_flags: bool;
    // C enums are enums, and each member is also an untyped integer constant under its C name, as C programs use them
    // (`Bindings_Generator`'s `enum_values_as_constants`).
    enum_constants: bool;
    // A function that takes a text as a pair of pointers (`text_begin`, `text_end`) also takes a `string`
    // (`Bindings_Generator`'s `string_pair_overloads`).
    string_pair_overloads: bool;
    // Integer parameters written as another type, as {function, parameter, type}: a parameter the header takes as a plain
    // integer that holds the values of an enum or `enum_flags` the module declares.
    parameter_types: [][3] string;
    // The same for the integer a function returns, as {function, type}.
    result_types: [][2] string;
    // C enums, by name, whose constants under their C names have the enum's type instead of being untyped integers
    // (`Bindings_Generator`'s `typed_enum_constants`).
    typed_enum_constants: [] string;
    // Pointer parameters written as a pointer to another type, as {function, parameter, type}: a parameter the header
    // takes as a pointer to a union of a 64-bit integer, which public code passes a pointer to the integer.
    pointer_parameter_types: [][3] string;
    // The same for members of records, as {record, member, type}; a `*` in the record's name stands for any text.
    member_types: [][3] string;
    // Typedefs of an integer written as an enum the module declares, as {typedef, enum}.
    typedef_types: [][2] string;
    // The headers are in the macOS SDK, which the `sdk` pin names.
    host_sdk: bool;
    // Headers whose path holds one of these are bound although they are system headers, as the umbrella header's own.
    bound_paths: [] string;
    // Enum values keep the C names and are visible in the module itself, as C programs use them.
    c_enums: bool;
    // Functions to leave out by name, for a function that a record of the same name stays beside, and methods as
    // `Class.method`. A virtual method stays in the vtable.
    omit_functions: [] string;
    // Enums are enums, and their values are also visible in the module itself under their C names.
    typed_enums: bool;
    // Enums whose values share a prefix that the header's own last value (`CURL_LAST`) hides, as {enum, prefix}.
    enum_prefixes: [][2] string;
    // Typedefs written as the type they stand for.
    unwrap: [] string;
    // Parses the headers as C++ whatever their extension, with the C++ library in reach; a `.h` file is read as C++ anyway.
    cplusplus: bool;
    // Parses the headers as Objective-C, so that classes and protocols are bound.
    objective_c: bool;
    // With `objc_methods_only`, an Objective-C class or protocol keeps only the methods `objc_methods` names, as {class,
    // selectors}: a module binds what the standard library calls and not a whole framework. A class that is not named
    // stays as a record with no methods, so that the types the others name resolve. An entry without selectors binds
    // every method of its class. A selector is written as the header does (`setTitle:`).
    objc_methods_only: bool;
    objc_methods: [] Objc_Methods;
    // The headers declare COM interfaces: their non-virtual member functions are inline helpers with no symbol.
    com_interfaces: bool;
    // `typedef int X;` next to `enum X_ { ... }`: the enum is named X and stands for the typedef.
    paired_enums: bool;
    // C++ namespaces whose members are written at file scope, and prefixes taken off every name.
    flatten: [] string;
    // C++ namespaces that stand for a C library, as {namespace, prefix}: their members are written at file scope under
    // their C names and bind to the C symbols (`Bindings_Generator`'s `namespace_prefixes`).
    namespace_prefixes: [][2] string;
    // C++ classes that wrap Objective-C objects are the classes and protocols they stand for, and `objc_superclasses`
    // gives the class one inherits from when the header does not say, as {class, superclass} (`objc_message_wrappers`).
    objc_message_wrappers: bool;
    objc_superclasses: [][2] string;
    // Packed records are aligned as their members when that moves none of them (`align_packed_records`).
    align_packed_records: bool;
    strip_prefix: [] string;
    // Leaves out the accessors for bitfield members; the members stay as their storage.
    omit_bitfield_helpers: bool;
    // Records and variables written under another name, as {C name, name}: a record that shares its name with a function.
    renames: [][2] string;
    // Functions written under another name and still linked under their own, as {C name, name}: a function that a
    // hand-written wrapper of the same name calls (`.["stat", "c_stat"]` writes `c_stat :: ... #foreign libc "stat";`).
    rename_functions: [][2] string;
    // Records written as a type the preamble brings in, as {C name, type}: `.["ImVec2", "Vector2"]` leaves the record out
    // and writes `ImVec2 :: Vector2;`. The type must have the record's layout.
    // A type of the same name only leaves the record out, for one the preamble imports under its own name.
    record_aliases: [][2] string;
    // A variadic function with a printf format is bound as `<name>_CFormat`, and `<name>` takes a Jai format string and
    // its arguments (`Bindings_Generator`'s `generate_printf_wrappers`).
    printf_wrappers: bool;
    // More headers and defines when the declarations are for Windows.
    // Typedefs the module declares differently without changing the size: `bool` for a byte, or an
    // integer type whose first letter, `u` or `s`, sets the signedness while the width stays the typedef's.
    typedef_overrides: [][2] string;
    // Typedefs declared as distinct integer types that take other integers as their own bits, as {C name, types}:
    // `.{"GLsizei", .["s32", "u32"]}` writes `GLsizei :: #type,isa s32 #from(s32, u32);` (docs/spec/extensions/distinct-type-extensions.md).
    typedef_from: [] Typedef_From;
    // The system types that the bound declarations name are bound too, from whichever header declares them.
    bind_referenced_types: bool;
    // What differs when the declarations are for Linux, which has a file for each CPU read from that CPU's own headers:
    // the preamble (when it is not empty) and whether the system types the declarations name are bound.
    linux_preamble: string;
    linux_bind_referenced_types: bool;
    // Function-like macros are inline procedures when their bodies give their types (`bind_function_like_macros`).
    // `function_macro_types` gives the types of a macro whose body does not, and `function_macro_parameter_types`
    // writes a type in place of one the body gives, as {inferred, written}.
    function_macros: bool;
    function_macro_types: [] Macro_Types;
    function_macro_parameter_types: [][2] string;
    // A macro that is another name for a C type names the Jai type (`bind_type_macros`).
    type_macros: bool;
    // A file of `function identifier library` lines: the library each listed function is in, with the identifier it is
    // declared as. `generate.py` writes it from the import definitions of the MinGW-w64 C runtime.
    libraries_file: string;
    // A file of `function parameter...` lines: the parameters of each listed function that its metadata marks optional.
    // A pointer among them gets the default `null`, so a call can name the arguments after it. `generate.py` writes it.
    optional_arguments_file: string;
    // A file of `function parameter name default` lines: the name a parameter is written under and the value it takes
    // when the call leaves it out, each `-` when the parameter keeps its name or has no default. `generate.py` writes it
    // from `windows-parameters.json`.
    parameter_names_file: string;
    // A file of `record member type over` lines: a member the headers lack, added to its record over another member.
    // `generate.py` writes it from `windows-members.json`.
    member_overlays_file: string;
    // A file of the types the module's metadata gives that the headers write as integers, one per line:
    // `enum NAME INTEGER flags|plain MEMBER VALUE...` declares an enum, `alias TYPEDEF NAME` says the header spells
    // the type NAME as the typedef TYPEDEF, `parameter FUNCTION PARAMETER NAME` types an integer parameter, and
    // `untyped MACRO VALUE` writes a macro that casts an enum member as the member's untyped value. A header typedef of
    // the enum's own name is written as the enum. `generate.py` writes it from the Windows metadata.
    metadata_types_file: string;
    // The functions the headers define `static` are bound to wrapper symbols named `<wrapper_prefix><name>`, and C source
    // that exports each (`--wrappers=FILE`) is written for the library to compile in. So are the functions the headers
    // declare under the prefix, which a C file of wrappers for macros holds: the prefix is taken off their names, and so
    // is anything after a `__` (`JAI_X_Name__Type` and `JAI_X_Name__Other` are two overloads of `Name`). The next two
    // complete a wrapper's declaration, before its return type and before its name (`SDL_DECLSPEC`, `SDLCALL`).
    wrapper_prefix: string;
    wrapper_specifiers: string;
    wrapper_convention: string;
    // Structs that hold the functions as members (`procedure_tables`).
    procedure_tables: [] Procedure_Table;
    windows_headers: [] string;
    windows_defines: [] string;
    // Reads Microsoft's attributes, such as the `uuid` of an interface, on a target of another compiler.
    microsoft_extensions: bool;
    // The members of a record take the values of the header's initializer macro for it (`member_defaults_from_initializer_macros`).
    member_defaults: bool;
    // An enum value whose name ends so is left out (`strip_enum_values_with_suffix`).
    strip_enum_values_with_suffix: string;
    // Integer typedefs are the enums of the `static const` values named for them (`typedef_enums_from_constants`).
    typedef_enums_from_constants: bool;
    // Declarations written to files of their own, each beside the module's file with the group's name added
    // (`declarations-prototypes.jai` next to `declarations.jai`), so that the module can load or leave out each group
    // with a module parameter. A declaration belongs to the first group that selects it; the others stay in the module's
    // own file. `generate.py` asks for the names with `--groups` and has one run write each group (`--group=NAME`).
    groups: [] Output_Group;
    // The group that holds what no group selects, including a declaration that a macro expands to and so has no
    // header. The module's own file is then empty and is not written.
    remainder: string;
    // Leaves out the `#assert`s of record layouts, which hold for the CPU the headers were read for only.
    no_layout_checks: bool;
    // Headers, as pin paths, whose compound-literal macros are written as constants:
    // `#define RED CLITERAL(Color){ 230, 41, 55, 255 }` is `RED :: Color.{ 230, 41, 55, 255 };`.
    record_constants: [] string;
}

// The methods of one Objective-C class that a module binds (`Module.objc_methods`).
Objc_Methods :: struct @Json(default, deny_unknown_fields) {
    class: string;
    selectors: [] string;
}

// One struct of the functions a program looks up (`procedure_tables`).
Procedure_Table :: struct @Json(default, deny_unknown_fields) {
    name: string;
    sections: [] string;
}

// The types of one function-like macro, as `function_like_macro_types` takes them.
Macro_Types :: struct @Json(default, deny_unknown_fields) {
    name: string;
    parameters: [] string;
    result: string;
}

// A set of top-level declarations that are written to a file of their own.
Typedef_From :: struct @Json(default, deny_unknown_fields) {
    name: string;
    from: [] string;
}

Output_Group :: struct @Json(default, deny_unknown_fields) {
    name: string;
    // Selects the functions declared at file scope.
    functions: bool;
    // Selects the functions that no header declares because a macro expands to them (the C library's math functions).
    unlocated_functions: bool;
    // Selects the declarations with these names.
    names: [] string;
    // Selects every declaration made in a header whose path holds one of these.
    paths: [] string;
    // Does not select a declaration made in a header whose path holds one of these, whatever `paths` says.
    except_paths: [] string;
}

// Names the folder a pinned source was fetched into: a path of a module starts with a pin's name.
add_pin :: (name: string, folder: string) {
    array_add(*pins, .[name, folder]);
}

array_find_group :: (groups: [] Output_Group, name: string) -> bool {
    for groups if it.name == name return true;

    return false;
}

// Writes the declarations of `module` to `output`, led by the comment `header`. `group` is the group of
// declarations to write, or empty for the module's own file; `wrappers` is where the C source of its wrappers
// goes, and `inline_definitions` the C++ source of what its headers define inline, or empty for none. Ends the program when generation fails.
//
//     add_pin("lz4", "/path/to/lz4-1.11.1");
//     generate_module(module, "", "declarations.jai", "// Generated.\n", "", .[]);
generate_module :: (module: *Module, group: string, output: string, header: string, wrappers: string, clang_arguments: [] string, system_include_paths: [] string = .[], inline_definitions := "") {
    options: B.Generate_Bindings_Options;

    // The module's own folders come first: the machine may have another version of a header they hold.
    for module.system_includes array_add(*options.system_include_paths, pinned_path(it));

    // Folders given here replace the ones the generator would ask the C compiler for.
    for system_include_paths array_add(*options.system_include_paths, it);
    if !system_include_paths.count array_add(*options.system_include_paths, B.GENERATOR_DEFAULT_SYSTEM_INCLUDE_PATH);

    apply_module_options(*options, module, clang_arguments);

    library_lines: String_Builder;
    library: B.Library_Info;
    library.identifier = module.library;
    library.is_system_library = true;
    state := Visit_State.{ module = module, library = *library, group = group };

    require_group(module, group);

    if module.libraries_file read_libraries_file(*state, *library_lines, module.libraries_file);
    if module.optional_arguments_file read_optional_arguments_file(*state, *options, module.optional_arguments_file);

    if module.parameter_names_file read_parameter_names(*state, module.parameter_names_file);
    if module.member_overlays_file read_member_overlays(*options, module.member_overlays_file);

    if module.metadata_types_file read_metadata_types(*state, module.metadata_types_file);

    for module.prefix_libraries {
        other: B.Library_Info;
        other.identifier = it[1];
        other.is_system_library = true;
        array_add(*state.others, other);
    }

    if module.wrapper_prefix {
        for module.headers if begins_with(it, "@") && ends_with(it, ".c") state.wrapped = wrapped_names(module, pinned_path(slice(it, 1, it.count - 1)));
    }

    options.visitor_with_data = visit;
    options.visitor_data = *state;

    header_builder: String_Builder;

    append(*header_builder, header);
    append(*header_builder, "\n#scope_file\n\n");

    if BINDINGS_OS == Operating_System_Tag.LINUX && module.linux_preamble.count append(*header_builder, module.linux_preamble);
    else {
        if module.pointer_difference append(*header_builder, "#if size_of(*void) == 4 {\n    ptrdiff_t :: s32;\n} else {\n    ptrdiff_t :: s64;\n}\n");
        append(*header_builder, module.preamble);
    }

    append(*header_builder, "\n");
    append(*header_builder, builder_to_string(*library_lines));
    append(*header_builder, "\n\n#scope_export\n\n");
    if module.exported append(*header_builder, module.exported);
    if module.exported append(*header_builder, "\n\n");
    for module.record_aliases if it[0] != it[1] print_to_builder(*header_builder, "% :: %;\n", it[0], it[1]);
    if module.record_aliases.count append(*header_builder, "\n");

    options.header = builder_to_string(*header_builder);
    if inline_definitions options.inline_definitions_name = tprint("jai_%_inline_definitions", module.name);

    builder, ok := B.generate_bindings(options);
    if !ok || builder.failed exit(1);

    if wrappers {
        if !module.wrapper_prefix {
            print("% has no wrapper_prefix\n", module.name);
            exit(2);
        }

        forget_declarations(*state);
        options.header = wrapper_source_head(module);
        if !B.generate_static_wrappers(options, wrappers) exit(1);
    }

    if inline_definitions {
        forget_declarations(*state);
        options.header = inline_definitions_head(module);
        if !B.generate_inline_definitions(options, inline_definitions) exit(1);
    }

    // The declarations may end in a file-scope section.
    // The enums of the module's metadata that the declarations of this run use. A module in groups has them in the
    // file of each group that uses them, which `generate.py` moves to a part of their own when several do.
    if module.record_constants.count {
        append(*builder, "\n#scope_export\n");
        for module.record_constants append_record_constants(*builder, pinned_path(it));
    }

    if state.metadata_enums.count append(*builder, "\n#scope_export\n");
    for state.metadata_enums if it.used append_metadata_enum(*builder, it);

    if !write_entire_file(output, *builder) exit(1);
}

#scope_file

// The C text that precedes a module's wrappers: its defines and the headers it includes. A module without a folder has its
// headers' pins in their paths, which no include folder holds.
wrapper_source_head :: (module: *Module) -> string {
    builder: String_Builder;

    append_defines(*builder, module);

    for module.headers {
        if begins_with(it, "@") continue;
        if module.folder print_to_builder(*builder, "#include <%>\n", it);
        else print_to_builder(*builder, "#include \"%\"\n", pinned_path(it));
    }

    return builder_to_string(*builder);
}

// The C++ text that precedes a module's inline definitions: its defines and the headers it includes, by their paths.
inline_definitions_head :: (module: *Module) -> string {
    builder: String_Builder;

    append_defines(*builder, module);

    for module.headers if !ends_with(it, ".c") && !ends_with(it, ".cpp") print_to_builder(*builder, "#include \"%\"\n", pinned_path(header_in_pin(module, it)));

    return builder_to_string(*builder);
}

// The defines and the forced includes that the module's headers are read with.
append_defines :: (builder: *String_Builder, module: *Module) {
    for module.defines {
        _, name, value := split_from_left(it, #char "=");
        print_to_builder(builder, "#define % %\n", name, ifx value.count then value else "1");
    }

    for module.forced_includes print_to_builder(builder, "#include \"%\"\n", it);
}

// Forgets the declarations of the generation before, so that the headers can be read again. The arrays' own memory went
// with that generation too: they were filled while its pool was the allocator.
forget_declarations :: (state: *Visit_State) {
    Initialize(*state.paired_typedefs);
    Initialize(*state.paired_enums);
    Initialize(*state.renamed);
}

// Stops unless `module` has a group named `group`, which may be empty.
require_group :: (module: *Module, group: string) {
    if !group return;

    for module.groups if it.name == group return;
    if group == module.remainder return;

    print("% has no group %\n", module.name, group);
    exit(2);
}

// The generator options a module's settings ask for, and the clang arguments after `--`.
apply_module_options :: (options: *B.Generate_Bindings_Options, module: *Module, clang_arguments: [] string) {
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    // The libraries are not loaded: every function binds to the module's own library constant.
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    // A COM header's inline functions, among them the `__mingw_uuidof` specialization of each interface, have no symbol
    // in the library.
    if module.com_interfaces options.strip_flags |= .INLINED_FUNCTIONS;

    options.generate_bitfield_helpers = !module.omit_bitfield_helpers;
    options.generate_printf_wrappers = module.printf_wrappers;
    options.generate_library_declarations = false;
    if module.no_layout_checks options.generate_compile_time_struct_checks = false;

    // Constants such as `VK_API_VERSION_1_0` are written through function-like macros and are bound by value.
    options.bind_function_like_macro_uses = true;

    for module.headers array_add(*options.source_files, pinned_path(header_in_pin(module, it)));
    for module.system_types array_add(*options.system_types_to_include, it);

    if module.bind_referenced_types || (BINDINGS_OS == Operating_System_Tag.LINUX && module.linux_bind_referenced_types) options.bind_referenced_system_types = true;

    options.bind_type_macros = module.type_macros;

    for module.procedure_tables array_add(*options.procedure_tables, .{ name = it.name, sections = it.sections });

    if module.function_macros {
        options.bind_function_like_macros = true;
        for module.function_macro_types array_add(*options.function_like_macro_types, .{ name = it.name, parameters = it.parameters, result = it.result });
        for module.function_macro_parameter_types array_add(*options.function_like_macro_parameter_types, it);
    }

    if module.c_enums {
        options.c_enum_emulation = true;
        options.c_enum_integers = true;
        options.strip_enum_prefixes = false;
        options.auto_detect_enum_prefixes = false;
    }

    if module.string_pair_overloads options.string_pair_overloads = true;
    if module.enum_constants options.enum_values_as_constants = true;
    for module.typed_enum_constants array_add(*options.typed_enum_constants, it);

    // Integer types that the headers give named values are written as enums, in every module.
    options.infer_integer_enums = true;

    if module.typed_enums {
        options.c_enum_emulation = true;
        options.strip_enum_prefixes = false;
        options.auto_detect_enum_prefixes = false;
    }

    for module.bound_paths array_add(*options.path_fragments_to_treat_as_non_system_paths, it);
    for module.infer_macro_enums array_add(*options.infer_macro_enums, it);
    for module.typedef_enums_from_macros array_add(*options.typedef_enums_from_macros, it);

    options.bit_enums_are_flags = module.bit_enums_are_flags;
    for module.enum_prefixes array_add(*options.strip_enum_value_prefixes, it);
    for module.unwrap array_add(*options.typedef_prefixes_to_unwrap, it);
    for module.includes array_add(*options.include_paths, pinned_path(it));
    for module.forced_includes array_add(*options.extra_clang_arguments, "-include", it);

    if BINDINGS_OS == Operating_System_Tag.WINDOWS {
        for module.windows_forced_includes array_add(*options.extra_clang_arguments, "-include", it);
    }

    options.member_defaults_from_initializer_macros = module.member_defaults;
    options.strip_enum_values_with_suffix = module.strip_enum_values_with_suffix;
    options.typedef_enums_from_constants = module.typedef_enums_from_constants;
    options.static_wrapper_prefix = module.wrapper_prefix;
    options.static_wrapper_specifiers = module.wrapper_specifiers;
    options.static_wrapper_convention = module.wrapper_convention;

    for module.defines array_add(*options.extra_clang_arguments, tprint("-D%", it));

    if BINDINGS_OS == Operating_System_Tag.WINDOWS {
        for module.windows_headers array_add(*options.source_files, pinned_path(ifx module.folder then tprint("%/%", module.folder, it) else it));
        for module.windows_defines array_add(*options.extra_clang_arguments, tprint("-D%", it));
    }

    if module.host_sdk array_add(*options.extra_clang_arguments, "-isysroot", pinned_path("sdk/"));

    if module.cplusplus {
        array_add(*options.extra_clang_arguments, "-x", "c++");
    }

    if module.microsoft_extensions array_add(*options.extra_clang_arguments, "-fms-extensions");

    if module.objective_c {
        array_add(*options.extra_clang_arguments, "-x", "objective-c", "-fobjc-arc");
    }

    for module.flatten array_add(*options.flatten_namespaces, it);
    for module.strip_prefix array_add(*options.strip_prefixes, it);
    for module.namespace_prefixes array_add(*options.namespace_prefixes, it);
    for module.objc_superclasses array_add(*options.objc_superclasses, it);

    options.objc_message_wrappers = module.objc_message_wrappers;
    options.align_packed_records = module.align_packed_records;

    array_add(*options.extra_clang_arguments, ..clang_arguments);
}

// The libraries file lists each function with its library and the library's system name.
read_libraries_file :: (state: *Visit_State, library_lines: *String_Builder, file: string) {
    text, found := read_entire_file(file);
    if !found {
        print("cannot read %\n", file);
        exit(1);
    }

    for line: split(text, "\n") {
        parts := split(line, " ");
        if parts.count != 3 continue;

        table_set(*state.function_libraries, copy_string(parts[0]), copy_string(parts[1]));

        known := false;
        for other: state.others if other.identifier == parts[1] known = true;
        if known continue;

        other: B.Library_Info;
        other.identifier = copy_string(parts[1]);
        other.is_system_library = true;
        array_add(*state.others, other);
        print_to_builder(library_lines, "% :: #library,system \"%\"; @native(external)\n", parts[1], parts[2]);
    }
}

// The optional-arguments file lists the parameters that may be left out of a call.
read_optional_arguments_file :: (state: *Visit_State, options: *B.Generate_Bindings_Options, file: string) {
    text, found := read_entire_file(file);
    if !found {
        print("cannot read %\n", file);
        exit(1);
    }

    for line: split(text, "\n") {
        parts := split(line, " ");
        if parts.count < 2 continue;

        table_set(*state.optional_arguments, copy_string(parts[0]), parts);
    }

    options.optional_argument = is_optional_argument;
    options.optional_argument_data = state;
}

pins: [..][2] string;

// The constants of the compound-literal macros of the header at `path`, one line each.
append_record_constants :: (builder: *String_Builder, path: string) {
    text, found := read_entire_file(path);
    if !found {
        print("cannot read %\n", path);
        exit(1);
    }

    for line: split(text, "\n") {
        is_define, _, rest := split_from_left(line, "#define ");
        if !is_define || !begins_with(line, "#define ") continue;

        named, name, value := split_from_left(trim(rest), #char " ");
        if !named continue;

        value = trim(value);
        if begins_with(value, "CLITERAL") value = slice(value, "CLITERAL".count, value.count - "CLITERAL".count);
        if !begins_with(value, "(") continue;

        closed, type, body := split_from_left(slice(value, 1, value.count - 1), #char ")");
        if !closed || !begins_with(body, "{") continue;

        ended, items, _ := split_from_left(slice(body, 1, body.count - 1), #char "}");
        if !ended continue;

        parts := split(items, ",");
        for *parts it.* = trim(it.*);

        values := join(..parts, separator = ", ");

        defer free(values);

        print_to_builder(builder, "% :: %.{ % };\n", name, type, values);
    }
}

// `path` with its pin's name replaced by the folder the pin was fetched into.
pinned_path :: (path: string) -> string {
    _, pin, rest := split_from_left(path, #char "/");
    for pins if it[0] == pin return tprint("%/%", it[1], rest);

    print("% names no pin given on the command line\n", path);
    exit(2);

    return "";
}

// The header `name` as a path that starts with its pin: relative to the module's folder, or a pin's own
// path when it starts with `@`.
header_in_pin :: (module: *Module, name: string) -> string {
    if begins_with(name, "@") return slice(name, 1, name.count - 1);

    return ifx module.folder then tprint("%/%", module.folder, name) else name;
}

Visit_State :: struct {
    module: *Module;
    // The group of declarations this run writes, or empty for the module's own file.
    group: string;
    library: *B.Library_Info;
    others: [..] B.Library_Info;
    function_libraries: Table(string, string);
    optional_arguments: Table(string, [] string);
    parameter_entries: [..] Parameter_Entry;
    paired_typedefs: [..] *B.Declaration;
    paired_enums: [..] *B.Declaration;
    metadata_enums: [..] Metadata_Enum;
    // {typedef, type}: the header's typedef stands for the metadata's type.
    metadata_aliases: [..][2] string;
    // The names the module's C file of wrappers declares, taken off the prefix.
    wrapped: [..] string;
    // {function, parameter, type}.
    metadata_parameters: [..][3] string;
    // {macro, value}: an enum member the header writes as a cast, written as its untyped value.
    metadata_untyped: [..][2] string;
    // The parameters and typedefs written as a metadata type, with the type the header gives them.
    renamed: [..] Renamed_Type;
}

Renamed_Type :: struct {
    declaration: *B.Declaration;
    original: *B.CType;
    name: string;
}

// An enum of the module's metadata, written after the declarations once a typedef or a parameter names it.
Metadata_Enum :: struct {
    name: string;
    integer: string;
    flags: bool;
    members: [..][2] string;
    used: bool;
    // The headers declare something else under the name, so the enum is not written.
    blocked: bool;
}

// Reads the module's `parameter_names_file` at `path` into `state`.
read_parameter_names :: (state: *Visit_State, path: string) {
    text, found := read_entire_file(path);
    if !found {
        print("cannot read %\n", path);
        exit(1);
    }

    for line: split(text, "\n") {
        parts := split(line, " ");
        if parts.count != 4 continue;

        entry: Parameter_Entry;
        entry.function = copy_string(parts[0]);
        entry.parameter = copy_string(parts[1]);
        entry.name = copy_string(parts[2]);
        entry.default_value = copy_string(parts[3]);
        array_add(*state.parameter_entries, entry);
    }
}

// Reads the module's `member_overlays_file` at `path` into `options.member_overlays`.
read_member_overlays :: (options: *B.Generate_Bindings_Options, path: string) {
    text, found := read_entire_file(path);
    if !found {
        print("cannot read %\n", path);
        exit(1);
    }

    for line: split(text, "\n") {
        parts := split(line, " ");
        if parts.count != 4 continue;

        array_add(*options.member_overlays, .{
            record = copy_string(parts[0]), member = copy_string(parts[1]), type = copy_string(parts[2]), over = copy_string(parts[3])
        });
    }
}

// Reads the module's `metadata_types_file` at `path` into `state`.
read_metadata_types :: (state: *Visit_State, path: string) {
    text, found := read_entire_file(path);
    if !found {
        print("cannot read %\n", path);
        exit(1);
    }

    for line: split(text, "\n") {
        parts := split(line, " ");
        if parts.count >= 4 && parts[0] == "enum" {
            entry := array_add(*state.metadata_enums);
            entry.name = copy_string(parts[1]);
            entry.integer = copy_string(parts[2]);
            entry.flags = parts[3] == "flags";
            for index: 0..(parts.count - 4) / 2 - 1 array_add(*entry.members, .[copy_string(parts[4 + index * 2]), copy_string(parts[5 + index * 2])]);
        } else if parts.count == 3 && parts[0] == "alias" {
            array_add(*state.metadata_aliases, .[copy_string(parts[1]), copy_string(parts[2])]);
        } else if parts.count == 4 && parts[0] == "parameter" {
            array_add(*state.metadata_parameters, .[copy_string(parts[1]), copy_string(parts[2]), copy_string(parts[3])]);
        } else if parts.count == 3 && parts[0] == "untyped" {
            array_add(*state.metadata_untyped, .[copy_string(parts[1]), copy_string(parts[2])]);
        }
    }
}

// Applies the metadata types to the top-level declaration `decl`. Returns true when `decl` is left out because a
// metadata enum takes its place.
apply_metadata_types :: (state: *Visit_State, decl: *B.Declaration) -> bool {
    if decl.kind == .MACRO_DEFINITION for state.metadata_untyped if it[0] == decl.name {
        value, ok := string_to_int(it[1]);

        assert(ok, "metadata value % of % is not an integer", it[1], it[0]);

        literal := New(B.Literal);
        literal.kind = .LITERAL;
        literal.literal_kind = .INTEGER;
        literal.int_value = value;
        decl.expression = literal;

        type := New(B.CType);
        type.number_flags = ._64BIT | .SIGNED;
        type.size = 8;
        type.alignment = 8;
        decl.type = type;
    }

    // A typedef named as a type of the metadata is written as that type, and one that the header spells the type with
    // (`#define BOOL WINBOOL`) stands for it. Any other declaration takes the name from a metadata enum.
    if decl.kind != .TYPEDEF || !is_plain_integer(decl.type) {
        block_metadata_enum(state, decl.output_name);
        return false;
    }

    if use_metadata_enum(state, decl.name) {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    for state.metadata_aliases if it[0] == decl.name && use_metadata_enum(state, it[1]) rename_type(state, decl, it[1]);

    return false;
}

// The enum of the module's metadata named `name`, marked as written; null when there is none or its name is taken.
use_metadata_enum :: (state: *Visit_State, name: string) -> *Metadata_Enum {
    for *state.metadata_enums if it.name == name && !it.blocked {
        it.used = true;
        return it;
    }

    return null;
}

// Writes `declaration`, a parameter or a typedef, with the metadata type `name` in place of its integer type.
rename_type :: (state: *Visit_State, declaration: *B.Declaration, name: string) {
    array_add(*state.renamed, .{ declaration, declaration.type, name });

    result := New(B.CType);
    result.* = declaration.type.*;
    result.flags &= ~ .SHARED;
    result.hardcoded_jai_string = name;
    declaration.type = result;
}

// Gives up the metadata enum named as the declaration `name` the headers make: what was written with it gets its
// header type back.
block_metadata_enum :: (state: *Visit_State, name: string) {
    for *entry: state.metadata_enums if entry.name == name {
        entry.blocked = true;
        entry.used = false;

        for state.renamed if it.name == name it.declaration.type = it.original;
    }
}

// Whether `decl` is a `const` variable of an integer type with a value, which is written as a constant.
is_integer_constant :: (decl: *B.Declaration) -> bool {
    if decl.kind != .DECLARATION || !decl.expression || !decl.type return false;
    if !(decl.decl_flags & .IS_CONST) && !(decl.type.flags & .CONST) return false;

    return is_plain_integer(decl.type);
}

// Whether `decl` is a `const` variable with a value that is written as a constant: a number, an enum, a record or an array.
is_value_constant :: (decl: *B.Declaration) -> bool {
    if is_integer_constant(decl) return true;
    if decl.kind != .DECLARATION || !decl.expression || !(decl.decl_flags & .IS_CONST) return false;

    underlying := B.find_underlying_type(decl.type);

    return underlying && !underlying.pointer_to;
}

// Whether `type` is a plain integer: not a pointer, an enum or a record.
is_plain_integer :: (type: *B.CType) -> bool {
    underlying := B.find_underlying_type(type);

    return underlying && underlying.number_flags && !(underlying.number_flags & .FLOAT) && !underlying.pointer_to &&
           !underlying.type_of_enum && !underlying.type_of_struct && !(underlying.flags & .BOOL);
}

append_metadata_enum :: (builder: *String_Builder, entry: Metadata_Enum) {
    print_to_builder(builder, "\n% :: % % {\n", entry.name, ifx entry.flags then "enum_flags" else "enum", entry.integer);
    for entry.members print_to_builder(builder, "    % :: %;\n", it[0], it[1]);
    append(builder, "}\n");
}

// One line of the parameter names file: the public name of a header parameter and its default.
Parameter_Entry :: struct {
    function: string;
    parameter: string;
    name: string;
    default_value: string;
}

// Writes the parameters of the function `decl` under the names the module's table gives them and with the defaults it
// lists, then gives every optional pointer parameter the default `null`, wherever it is in the list.
adjust_parameters :: (state: *Visit_State, decl: *B.Declaration) {
    if !decl.type || !decl.type.type_of_function return;

    for entry: state.module.result_types {
        if entry[0] != decl.name continue;

        function := decl.type.type_of_function;

        assert(function.return_type != null && is_plain_integer(function.return_type), "% does not return an integer", entry[0]);

        result := New(B.CType);
        result.* = function.return_type.*;
        result.flags &= ~ .SHARED;
        result.hardcoded_jai_string = entry[1];
        function.return_type = result;
    }

    for argument: decl.type.type_of_function.arguments {
        if !argument || !argument.name.count continue;

        for entry: state.parameter_entries {
            if entry.function != decl.name || entry.parameter != argument.name continue;

            if entry.name != "-" argument.output_name = entry.name;
            if entry.default_value != "-" && !argument.expression argument.expression = B.create_literal(entry.default_value);
        }

        for entry: state.module.parameter_types {
            if entry[0] != decl.name || entry[1] != argument.name continue;

            assert(is_plain_integer(argument.type), "% of % is not an integer", entry[1], entry[0]);
            rename_type(state, argument, entry[2]);
        }

        for entry: state.module.pointer_parameter_types {
            if entry[0] != decl.name || entry[1] != argument.name continue;

            underlying := B.find_underlying_type(argument.type);

            assert(underlying != null && underlying.pointer_to != null, "% of % is not a pointer", entry[1], entry[0]);
            rename_type(state, argument, sprint("*%", entry[2]));
        }

        for entry: state.metadata_parameters {
            if entry[0] != decl.name || entry[1] != argument.name || !is_plain_integer(argument.type) continue;

            // A parameter the header already writes with the typedef that stands for the type keeps its spelling.
            spelled := argument.type.type_of_typedef;
            aliased := false;

            for alias: state.metadata_aliases if spelled && alias[0] == spelled.name && alias[1] == entry[2] aliased = true;

            if !aliased && use_metadata_enum(state, entry[2]) rename_type(state, argument, entry[2]);
        }

        if argument.expression continue;

        underlying := B.find_underlying_type(argument.type);
        is_pointer := underlying && underlying.pointer_to && !(underlying.flags & .REFERENCE);

        if is_pointer && is_optional_argument(decl, argument, state) argument.expression = B.create_literal("null");
    }
}

// Whether the module's metadata lists `argument` as optional for `function`.
is_optional_argument :: (function: *B.Declaration, argument: *B.Declaration, data: *void) -> bool {
    state := cast(*Visit_State) data;
    found, names := table_find(*state.optional_arguments, function.name);

    if !found return false;

    for 1..names.count - 1 if names[it] == argument.name return true;

    return false;
}

// Whether `name` matches `pattern`, in which a `*` stands for any text.
matches_pattern :: (pattern: string, name: string) -> bool {
    star := find_index_from_left(pattern, #char "*");
    if star < 0 return pattern == name;

    prefix := slice(pattern, 0, star);
    suffix := slice(pattern, star + 1, pattern.count - star - 1);

    return name.count >= prefix.count + suffix.count && begins_with(name, prefix) && ends_with(name, suffix);
}

omitted_by_prefix :: (module: *Module, name: string) -> bool {
    for module.omit_prefixes if begins_with(name, it) return true;

    return false;
}

// Whether `decl` is from a header that another module declares, which the module imports.
in_shared_header :: (module: *Module, decl: *B.Declaration) -> bool {
    if !module.shared_headers.count || !decl.location.file return false;

    location := B.to_string(decl.location);

    for module.shared_headers if contains(location, it) return true;

    return false;
}

// Writes the integer members of records and the integer typedefs that the module's `member_types` and `typedef_types`
// name as the enums it declares. `parent` is the record of a member, and null for a typedef.
apply_enum_types :: (state: *Visit_State, decl: *B.Declaration, parent: *B.Declaration) {
    if parent && decl.kind == .DECLARATION {
        for state.module.member_types {
            if it[1] != decl.name || !matches_pattern(it[0], parent.name) continue;

            assert(is_plain_integer(decl.type), "% of % is not an integer", it[1], parent.name);
            rename_type(state, decl, it[2]);
        }
    }

    if !parent && decl.kind == .TYPEDEF for state.module.typedef_types if it[0] == decl.name {
        assert(is_plain_integer(decl.type), "% is not an integer", it[0]);
        rename_type(state, decl, it[1]);
    }
}

// The name of the group of `module` that holds the top-level declaration `decl`, or empty when the declaration stays in
// the module's own file (no group selects it and the module has no `remainder`).
group_of :: (module: *Module, decl: *B.Declaration) -> string {
    for group: module.groups {
        if group.functions && decl.kind == .FUNCTION return group.name;
        if group.unlocated_functions && decl.kind == .FUNCTION && !decl.location.file return group.name;
        if array_find(group.names, decl.name) return group.name;

        if group.paths.count && decl.location.file {
            location := B.to_string(decl.location);

            for group.except_paths if contains(location, it) continue group;
            for group.paths if contains(location, it) return group.name;
        }
    }

    return module.remainder;
}

// Whether the declaration is left out of the output; it is marked so when it is.
leave_out :: (state: *Visit_State, decl: *B.Declaration, parent: *B.Declaration) -> bool {
    // Each run writes one group, the rest are left out of its file.
    if !parent && state.module.groups.count && group_of(state.module, decl) != state.group {
        // Another group's declaration is still named as the module names it, for the declarations here that use it.
        apply_renames(state.module, decl, parent);
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    if !parent && state.module.only.count && !array_find(state.module.only, decl.name) {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    if !parent && (array_find(state.module.omit, decl.name) || omitted_by_prefix(state.module, decl.name)) {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    if !parent && decl.kind == .FUNCTION && array_find(state.module.omit_functions, decl.name) {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    if parent && names_method(state.module.omit_functions, decl) && ((cast(*B.Function) decl).flags & .VIRTUAL) == 0 {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    if !parent && in_shared_header(state.module, decl) {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    // The methods of an Objective-C class that the module does not name are not bound (`Module.objc_methods_only`).
    if parent && state.module.objc_methods_only && decl.kind == .FUNCTION && !objc_method_wanted(state.module, parent, decl) {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    // The flag operators of a C++ header's enums are inline definitions: the library has no symbol for them.
    if !parent && decl.kind == .FUNCTION && begins_with(decl.name, "operator") {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    // A COM interface's non-virtual member functions are inline helpers, such as the by-value form of a
    // function that returns its result through a pointer: they have no table slot and no symbol.
    if parent && state.module.com_interfaces && decl.kind == .FUNCTION && ((cast(*B.Function) decl).flags & .VIRTUAL) == 0 {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return true;
    }

    return false;
}

// Whether `names` has the method `decl`, written as `Class.method` with the namespaces and classes around the class first.
names_method :: (names: [] string, decl: *B.Declaration) -> bool {
    if decl.kind != .FUNCTION return false;

    for name: names {
        rest := name;
        scope := decl;

        while scope && ends_with(rest, scope.name) {
            rest.count -= scope.name.count;
            scope = scope.parent;
            if !rest return scope == null;
            if rest[rest.count - 1] != #char "." break;

            rest.count -= 1;
        }
    }

    return false;
}

// Whether `method`, a member of the Objective-C class or protocol `owner`, is one the module binds: its selector is in
// the module's list for `owner`, or the list names `owner` with no selectors.
objc_method_wanted :: (module: *Module, owner: *B.Declaration, method: *B.Declaration) -> bool {
    if owner.kind != .STRUCT return true;

    flags := (cast(*B.Struct) owner).flags;
    if (flags & (.OBJC_INTERFACE | .OBJC_PROTOCOL | .OBJC_CATEGORY)) == 0 return true;

    for module.objc_methods {
        if it.class != owner.name continue;
        if !it.selectors.count return true;
        return array_find(it.selectors, method.name);
    }

    return false;
}

// A C++ header's `Name_` enum and its `Name` typedef are one type: the typedef is left out and the enum takes its name.
pair_enums_and_typedefs :: (state: *Visit_State, decl: *B.Declaration) {
    if decl.kind == .TYPEDEF {
        array_add(*state.paired_typedefs, decl);

        for state.paired_enums if tprint("%_", decl.output_name) == it.output_name {
            decl.decl_flags |= .OMIT_FROM_OUTPUT;
            it.output_name = decl.output_name;
        }
    } else if decl.kind == .ENUM && decl.output_name.count > 1 && decl.output_name[decl.output_name.count - 1] == #char "_" {
        array_add(*state.paired_enums, decl);

        if ends_with(decl.output_name, "Flags_") {
            paired := cast(*B.Enum) decl;
            paired.flags |= .IS_ENUM_FLAGS;
        }

        for state.paired_typedefs if tprint("%_", it.output_name) == decl.output_name {
            it.decl_flags |= .OMIT_FROM_OUTPUT;
            decl.output_name = it.output_name;
        }
    }
}

// The module's own integer or bool type for a typedef, and the types a distinct typedef takes.
override_typedef :: (state: *Visit_State, decl: *B.Declaration) {
    for state.module.typedef_overrides if it[0] == decl.name {
        overridden := New(B.CType);
        overridden.* = decl.type.*;

        if it[1] == "bool" {
            overridden.flags |= .BOOL;
        } else {
            assert(it[1].count > 1 && (it[1][0] == #char "u" || it[1][0] == #char "s"), "typedef override % is not bool or an integer type", it[1]);

            // A typedef of `bool` is written as the byte, with the width a number carries.
            if overridden.flags & .BOOL {
                overridden.flags &= ~ .BOOL;
                overridden.number_flags |= ._8BIT;
            }

            if it[1][0] == #char "u" overridden.number_flags &= ~ .SIGNED;
            else overridden.number_flags |= .SIGNED;
        }

        decl.type = overridden;
    }

    for state.module.typedef_from if it.name == decl.name {
        typedef := cast(*B.Typedef) decl;
        typedef.flags |= .ISA;
        typedef.from = it.from;
    }
}

// A function lives in the library its prefix or the libraries file names, and otherwise in the module's own.
bind_function_library :: (state: *Visit_State, decl: *B.Declaration) {
    decl.library = state.library;

    for prefix: state.module.prefix_libraries {
        if !begins_with(decl.name, prefix[0]) continue;
        for *other: state.others if other.identifier == prefix[1] decl.library = other;
    }

    found, identifier := table_find(*state.function_libraries, decl.name);

    if found {
        for *other: state.others if other.identifier == identifier decl.library = other;
    }
}

// The names of the functions the C file `path` defines under the module's wrapper prefix, without it.
wrapped_names :: (module: *Module, path: string) -> [..] string {
    names: [..] string;
    text, found := read_entire_file(path);

    if !found {
        print("cannot read %\n", path);
        exit(1);
    }

    rest := text;
    start := find_index_from_left(rest, module.wrapper_prefix);

    for 0..text.count {
        if start < 0 break;

        rest = slice(rest, start + module.wrapper_prefix.count, rest.count - start - module.wrapper_prefix.count);

        length := 0;

        for rest {
            if !is_alnum(it) && it != #char "_" break;
            length += 1;
        }

        name := slice(rest, 0, length);

        if !array_find(names, name) array_add(*names, copy_string(name));

        start = find_index_from_left(rest, module.wrapper_prefix);
    }

    return names;
}

// A function the module's wrappers hold is written under the name of what it wraps.
rename_wrapper :: (module: *Module, decl: *B.Declaration) {
    if !begins_with(decl.name, module.wrapper_prefix) return;

    decl.output_name = slice(decl.name, module.wrapper_prefix.count, decl.name.count - module.wrapper_prefix.count);
}

// A record, typedef or function the module renames is written under its new name.
apply_renames :: (module: *Module, decl: *B.Declaration, parent: *B.Declaration) {
    if parent return;
    if decl.kind == .STRUCT || decl.kind == .DECLARATION for module.renames if it[0] == decl.name decl.output_name = it[1];
    if decl.kind == .FUNCTION for module.rename_functions if it[0] == decl.name decl.output_name = it[1];
}

visit :: (decl: *B.Declaration, scope: *B.Declaration, data: *void) -> B.Declaration_Visit_Result {
    state := cast(*Visit_State) data;

    // The members of a namespace that stands for a C library are at file scope under their C names.
    parent := scope;

    if scope && scope.kind == .NAMESPACE for state.module.namespace_prefixes if it[0] == scope.name parent = null;

    if leave_out(state, decl, parent) return .STOP;

    if !parent && state.module.paired_enums pair_enums_and_typedefs(state, decl);

    // The member functions of a C++ record and the functions of a namespace are in the library too, except a COM interface's, which are reached through its table.
    if parent && !state.module.com_interfaces && decl.kind == .FUNCTION && !decl.library && !names_method(state.module.omit_functions, decl) decl.library = state.library;

    // The methods of an Objective-C class are sent through the runtime; the module's library only names the framework.
    if parent && (state.module.objective_c || state.module.objc_message_wrappers) && decl.kind == .FUNCTION && !decl.library decl.library = state.library;

    apply_renames(state.module, decl, parent);

    if !parent && decl.kind == .STRUCT for state.module.record_aliases if it[0] == decl.name {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return .STOP;
    }

    if !parent && decl.kind == .FUNCTION adjust_parameters(state, decl);

    apply_enum_types(state, decl, parent);

    if parent return .RECURSE;

    if apply_metadata_types(state, decl) return .STOP;

    if decl.kind == .TYPEDEF override_typedef(state, decl);

    // A static function or variable has no symbol to bind to; it shows up when a header's implementation
    // section is read for the extern ones it holds. A `static const` one has a value instead, which is
    // bound as a constant of the type the header declares for it (`VK_ACCESS_2_*`, `WGPU*Usage_*`).
    if decl.kind == .FUNCTION && state.module.wrapper_prefix rename_wrapper(state.module, decl);

    // What the file of wrappers declares is the function, where a header defines a macro of the same name on another system.
    if decl.kind == .FUNCTION && decl.storage_class == .Static && array_find(state.wrapped, decl.name) {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return .STOP;
    }

    if decl.kind == .DECLARATION && decl.storage_class == .Static && is_value_constant(decl) return .STOP;

    if (decl.kind == .FUNCTION && !state.module.wrapper_prefix || decl.kind == .DECLARATION) && decl.storage_class == .Static {
        decl.decl_flags |= .OMIT_FROM_OUTPUT;
        return .STOP;
    }

    if decl.kind == .FUNCTION && !decl.library bind_function_library(state, decl);

    // A global variable lives in the library: bind it there instead of declaring new storage. A constant whose value the
    // header gives needs no storage.
    has_value := (decl.decl_flags & .IS_CONST) != 0 && decl.expression != null;

    if decl.kind == .DECLARATION && !decl.library && !has_value && decl.storage_class != .Static {
        decl.library = state.library;
        decl.foreign_name = decl.name;
    }

    return .RECURSE;
}
