#scope_module

// Everything the generator holds while it reads headers and writes bindings.
//
// Declare one, pass it to [init_generator] and release it with [deinit_generator]. Its pointers refer to
// memory owned by the generator's session.
Generator :: struct {
    // The parsed translation unit.
    clang_index: CXIndex;
    translation_unit: CXTranslationUnit;
    tokens_to_free: [..] Token_Info;
    pointer_size: s64;

    // The declarations, in the order they are written.
    global_scope: Block;
    flattened_global_scope_members: [] *Declaration; // Namespaces folded in; see `flatten_namespaces`.
    declarations_for_global_scope: [..] *Declaration; // Moved out of their struct while writing.
    libraries: [..] *Library_Info;

    // Lookup tables.
    declarations_by_cursor: H.Table(CXCursor, *Declaration, cursor_hash, cursor_equal);
    unwrapped_typedefs: H.Table(string, *Typedef);
    extra_infos: H.Table(*Struct, Struct_Extra_Info);
    macros_converted_to_enum_values: H.Table(string, *Enum);
    filenames: H.Table(CXFile, string); // Lowercased, for locations.
    apple_sdk_files: H.Table(CXFile, bool); // Whether a file is inside an Apple SDK.
    include_guards: H.Table(CXFile, string); // The macro that guards each file; empty for an unguarded one.
    position_macros: [..] string; // The macros that read the place they are used at, so no declaration has their value.
    objc_class_names: [..] string; // The classes the headers look up in the Objective-C runtime.
    objc_class_names_read: bool;

    // Macros and other declarations that need a second pass.
    enum_macros: [..] *Enum;
    // Names a value of an enum of `typedef_enums_from_macros` is also written under, as constants beside it.
    enum_value_aliases: [..] Enum_Value_Alias;
    macro_token_replacements: [..] Replacement;
    extern_declarations: [..] *Declaration;
    anon_declarations: [..] *Declaration;
    structs_to_check: [..] *Struct;
    pending_bitfields: [..] *Bitfield;
    unique_objc_selectors: [..] string;
    com_uuids: [..] ComUuid;
    function_macros: [..] Function_Macro; // With `bind_function_like_macros` and `bind_type_macros`, written by `binding_function_macros`.

    // The canonical types, shared by every declaration that uses them.
    type_def_void: *CType;
    type_def_bool: *CType;
    type_def_char: *CType;
    type_def_u8: *CType;
    type_def_u16: *CType;
    type_def_u32: *CType;
    type_def_u64: *CType;
    type_def_u128: *CType;
    type_def_s8: *CType;
    type_def_s16: *CType;
    type_def_s32: *CType;
    type_def_s64: *CType;
    type_def_s128: *CType;
    type_def_float32: *CType;
    type_def_float64: *CType;
    type_def_pointer_to_void: *CType;
    type_def_ptr_void: *CType;
    type_def_jai_string: *CType;
    type_def_type: *CType;
    type_def_msvc_destructor_flags: *CType;
    type_def_objc_class: *CType;
    type_def_objc_selector: *CType;
    type_def_objc_id: *CType;
    type_def_objc_block_pointer: *CType;
    int128_was_referenced: bool;
    int128_was_written: bool; // The output names a 128-bit integer, which `Basic` has.
    limit_was_written: bool; // The output names the largest or smallest value of a type, which `Math` has.
    generated_printf_wrapper: bool; // The output needs `Basic` for a wrapper it wrote.

    // Printing state.
    tab_depth: s64;
    template_depth: s64;
    comment_max_width: s64; // Read from the formatter configuration the first time a comment is written.
    comment_enum: *Enum; // The enum whose value's comment is being written.
    comment_subject: string; // The C name of the declaration whose comment is being written, which the comment does not link to.
    procedure_tables: *void; // The internal `Procedure_Tables` of this output, whose functions and flags a comment does not link to.

    counts: struct {
        functions: s64;
        structs: s64;
        enums: s64;
        stripped: s64;
        ignored_system_declarations: s64;
    };

    // A C macro that is written as a different Jai expression.
    Replacement :: struct {
        macro: string;
        replacement: string;
    }
}

// A COM interface identifier found in a header.
ComUuid :: struct {
    name: string;
    uuid: string;
}

#scope_module
// A constant that names `value` inside its enum.
Enum_Value_Alias :: struct {
    value: *Declaration;
    name: string;
}

#scope_file
H :: #import "Hash_Table";

// The hash of `cursor`, so cursors can key `declarations_by_cursor`.
cursor_hash :: (cursor: CXCursor) -> u32 {
    return clang_hashCursor(cursor);
}

// Whether `a` and `b` are the same cursor, for `declarations_by_cursor`.
cursor_equal :: (a: CXCursor, b: CXCursor) -> bool {
    return clang_equalCursors(a, b) != 0;
}
