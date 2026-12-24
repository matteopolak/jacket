// test: only(.LINUX,.MACOS)
// With `procedure_tables`, the functions a program looks up are members of a struct, with a flag for each section of the
// headers that declares some, and the functions every library exports are in it as they are.
#import "Basic";
#import "String";
#import "Bindings_Generator";

omit_types :: (declaration: *Declaration, parent: *Declaration) -> Declaration_Visit_Result {
    // The flag of a section is no constant, so leaving its name out changes nothing.
    omitted := begins_with(declaration.name, "PFN") || declaration.name == "DM_ARB_flag_only";
    if !parent && omitted declaration.decl_flags |= .OMIT_FROM_OUTPUT;
    return .RECURSE;
}

main :: () {
    options: Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-procedure-tables.h", #filepath));
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.visitor = omit_types;
    array_add(*options.extra_clang_arguments, "-DDM_PROTOTYPES");
    array_add(*options.procedure_tables, .{ name = "Core", sections = .["DM_VERSION_*"] });
    array_add(*options.procedure_tables, .{ name = "Everything" });
    array_add(*options.procedure_tables, .{ name = "Extensions", sections = .["DM_*", "!DM_VERSION_*", "!DM_ARB_flag_only"] });
    array_add(*options.procedure_tables, .{ name = "Unversioned", sections = .["!DM_VERSION_*"] });

    builder, success := generate_bindings(options);
    text := builder_to_string(*builder);

    print("%\n", text);
    assert(success);

    core := slice_from(text, "Core :: struct #type_info_procedures_are_void_pointers #type_info_no_size_complaint {\n");
    everything := slice_from(text, "Everything :: struct #type_info_procedures_are_void_pointers #type_info_no_size_complaint {\n");

    for string.[
        "\n    DM_VERSION_1_5: bool;\n",
        "\n    DM_VERSION_2_0: bool;\n",
        "\n    dmFinish: (unit: s32, value: *float32) -> void #c_call;\n",
        "\n    dmActive: (unit: s32) -> void #c_call;\n",
        "\n    // Makes a sync object.\n    dmMakeSync: (first: DMfloat, second: s32) -> *DMsync #c_call;\n",
        "\n    dmClear :: (value: DMfloat) -> void #c_call #foreign __UnknownLib;\n",
    ] {
        assert(contains(core, it), "missing in Core: %", it);
        assert(contains(everything, it), "missing in Everything: %", it);
    }

    for string.["DM_EXT_label: bool;", "DM_ARB_flag_only: bool;", "dmLabelEXT: (text: *u8) -> void #c_call;"] {
        assert(!contains(core, it), "in Core: %", it);
        assert(contains(everything, it), "missing in Everything: %", it);
    }

    head :: " :: struct #type_info_procedures_are_void_pointers #type_info_no_size_complaint {\n";
    extensions := slice_from(text, tprint("Extensions%", head));
    unversioned := slice_from(text, tprint("Unversioned%", head));

    assert(contains(extensions, "dmLabelEXT:") && !contains(extensions, "dmMakeSync") && !contains(extensions, "DM_ARB_flag_only"));
    assert(contains(unversioned, "dmLabelEXT:") && !contains(unversioned, "dmMakeSync") && contains(unversioned, "DM_ARB_flag_only: bool;"));

    label := "DM_EXT_label: bool;";

    assert(find_index_from_left(everything, label) == find_index_from_right(everything, label), "one flag for a section");

    // The headers define it only for another system.
    assert(!contains(everything, "DM_ELSEWHERE"));

    top := slice(text, 0, find_index_from_left(text, "Core ::"));

    for string.["DM_VERSION_1_5", "DM_VERSION_2_0", "DM_EXT_label", "dmClear", "dmMakeSync"] assert(!contains(top, tprint("\n% ::", it)), "% is only a member", it);

    assert(contains(top, "\nDM_SYNC :: 0x10;") && contains(top, "\nDM_PLAIN :: 7;"), "constants stay at file scope");
    assert(contains(top, "// With `DM_EXT_label`, dmMakeSync labels a [DMsync].\nDM_PLAIN"), "a comment links to no member of a table");
}

// The struct that starts with `head`, to its end.
slice_from :: (text: string, head: string) -> string {
    at := find_index_from_left(text, head);

    assert(at >= 0, "missing %", head);
    rest := slice(text, at, text.count - at);

    return slice(rest, 0, find_index_from_left(rest, "\n}") + 1);
}

// Ours: generator output for procedure tables
//= exit 0
