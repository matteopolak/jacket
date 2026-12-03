// The state of one generator run.

#scope_file
#import "Basic";
#import "Hash_Table";
#scope_export

// Everything a run reads and builds. Prepare it with [init_generator] and release it with [deinit_generator].
Generator :: struct #type_info_none {
    global_scope: Block;
    pointer_size: s64;
    anon_declarations: [..] *Declaration;

    // Shared instances of the built-in types.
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
    type_def_objc_class: *CType;
    type_def_objc_selector: *CType;
    type_def_objc_block_pointer: *CType;
    type_def_objc_id: *CType;
    type_def_jai_string: *CType;
    type_def_type: *CType;
    type_def_msvc_destructor_flags: *CType;

    declarations_by_cursor: Table(CXCursor, *Declaration, get_hash_cxcursor, compare_cxcursors);

    macro_token_replacements: [..] Replacement;
    Replacement :: struct {
        location: Location;
        replacement: string;
    }

    enum_macros: [..] *Enum;
    macros_converted_to_enum_values: Table(string, *Enum);
    unwrapped_typedefs: Table(string, *Typedef);
    extern_declarations: [..] *Declaration;
    unique_objc_selectors: [..] string;
    libraries: [..] *Library_Info;
    com_uuids: [..] ComUuid;
    extra_infos: Table(*Struct, Struct_Extra_Info);
    pending_bitfields: [..] *Bitfield;
    structs_to_check: [..] *Struct;
    flattened_global_scope_members: [] *Declaration;
    declarations_for_global_scope: [..] *Declaration;
    int128_was_referenced: bool;
    generated_printf_wrapper: bool;

    // Line width for wrapping comments; 0 until the formatter settings have been read.
    comment_max_width: int;

    tab_depth := 0;
    template_depth := 0;

    clang_index: CXIndex;
    translation_unit: CXTranslationUnit;
    tokens_to_free: [..] Token_Info;
    filenames: Table(CXFile, string);

    counts: struct {
        ignored_system_declarations: u32;
        stripped: u32;
        functions: u32;
        structs: u32;
        enums: u32;
    }
}

// A COM interface identifier found in the headers.
ComUuid :: struct {
    location: Location;
    uuid: string;
}

// A token array returned by libclang, kept until the run ends.
Token_Info :: struct {
    token_pointer: *CXToken;
    num_tokens: u32;
}

#scope_module

get_hash_cxcursor :: (cursor: CXCursor) -> u32 {
    hash: u64 = 14695981039346656037;
    mix :: (hash: u64, value: u64) -> u64 {
        return (hash ^ value) * 1099511628211;
    }

    hash = mix(hash, cast,no_check(u64) cursor.kind);
    hash = mix(hash, cast,no_check(u64) cursor.xdata);
    for cursor.data hash = mix(hash, cast,no_check(u64) it);

    return cast,no_check(u32) (hash ^ (hash >> 32));
}

compare_cxcursors :: (a: CXCursor, b: CXCursor) -> bool {
    return a.kind == b.kind && a.xdata == b.xdata && a.data[0] == b.data[0] && a.data[1] == b.data[1] && a.data[2] == b.data[2];
}
