// Type information: what the compiler records about each type, and the flag sets it uses.
//
// Every `Type_Info` begins with the same two fields, so a `*Type_Info` can be cast to the record named by its `type`
// tag. The compiler fills the records in by member name; the debugger visualizers read them by the byte offsets listed in
// `editors/debugger/jai_values.py`.

// Which kind of type a `Type_Info` describes, and so which record follows the header.
// Sources: [@demonkingswarn/dix, module.jai:69], [@rluba/jai-postgres, module.jai:82], [@tsoding/markut, jai/modules/jaison/typed.jai:41]
Type_Info_Tag :: enum u32 {
    INTEGER :: 0;
    FLOAT :: 1;
    BOOL :: 2;
    STRING :: 3;
    POINTER :: 4;
    PROCEDURE :: 5;
    VOID :: 6;
    STRUCT :: 7;
    ARRAY :: 8;
    OVERLOAD_SET :: 9;
    ANY :: 10;
    ENUM :: 11;
    POLYMORPHIC_VARIABLE :: 12;
    TYPE :: 13;
    CODE :: 14;
    UNTYPED_LITERAL :: 15;
    UNTYPED_ENUM :: 16;
    SCOPE :: 17;
    VARIANT :: 18;
}

// The header of every type record. `runtime_size` is the size in bytes of a value of the type, or -1 while a struct is
// still being laid out.
// Sources: [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:03:39], [@jblow-2015-02-12-q-after-run-time-type-info, 0:23:35], [@steven-mccauley-2026-11-25-learning-jai-programming-episode-9, 0:40:44]
Type_Info :: struct {
    type: Type_Info_Tag;
    runtime_size: s64;
}

// An integer type; `signed` is false for `u8` and the other unsigned types.
// Sources: [@rluba/jai-postgres, module.jai:83], [@tsoding/markut, jai/modules/jaison/typed.jai:376], [@sogocze/jai_yyjson, wrapper.jai:303]
Type_Info_Integer :: struct {
    using #as info: Type_Info;
    signed: bool;
}

// Type information for a floating-point type.
// Sources: [@gufnz/jai, otherModules/Dynamic_Callback/utils.jai:284], [@breush/sloubi-chess, src/config.jai:137], [@drshapeless/json-parser, module.jai:387]
Type_Info_Float :: struct {
    using #as info: Type_Info;
}

// Type information for the `string` type.
// Sources: [@valigo-2025-11-07-jai-you-dont-need-python, 0:28:11], [@kujukuju/kodaserializer, module.jai:358], [@ostef/jai-fmt, any.jai:366]
Type_Info_String :: struct {
    using #as info: Type_Info;
}

// A pointer type. `null`'s type points to `void`.
// Sources: [@jblow-stream-2019-09-04-learning-design-patterns-webscale-big-data, 1:24:36], [@tsoding/markut, jai/modules/jaison/typed.jai:122], [@kujukuju/contiguousjsonjai, reader.jai:1192]
Type_Info_Pointer :: struct {
    using #as info: Type_Info;
    pointer_to: *Type_Info;
}

// An array type: `[N] T`, `[] T` or `[..] T`.
// Sources: [@rluba/jai-postgres, module.jai:424], [@tsoding/markut, jai/modules/jaison/typed.jai:75], [@kujukuju/contiguousjsonjai, reader.jai:1167]
Type_Info_Array :: struct {
    using #as info: Type_Info;
    element_type: *Type_Info;
    array_type: Array_Type;
    // The element count of a fixed array, -1 for the other two.
    array_count: s64;

    Array_Type :: enum u16 {
        FIXED :: 0;
        VIEW :: 1;
        RESIZABLE :: 2;
    }
}

// Properties of a procedure type or of a procedure's declaration.
// Sources: [@electro593/jai-json, modules/Cast_JSON.jai:795], [@tackwin/iceescape, Build.jai:76], [@shadowcurse/tempest, first.jai:336], [@gufnz/jaimodules-jai_parser, service/nodes.jai:344]
Procedure_Flags :: enum_flags u32 {
    // The body is defined outside this program (`#elsewhere`, `#foreign`).
    ELSEWHERE :: 0x1;
    IS_ELSEWHERE :: 0x1;
    // Written with `#compile_time` or `#compiler`.
    COMPILE_TIME_ONLY :: 0x2;
    IS_COMPILE_TIME_ONLY :: 0x2;
    POLYMORPHIC :: 0x4;
    // The type has no implicit context argument.
    HAS_NO_CONTEXT :: 0x8;
    // The C calling convention.
    C_CALL :: 0x20;
    IS_C_CALL :: 0x20;
    INTRINSIC :: 0x80;
    DEPRECATED :: 0x100;
    // Written with `#no_context`.
    SYNTACTICALLY_MARKED_AS_NO_CONTEXT :: 0x200;
    // A quick lambda (`(x) => x + 1`).
    QUICK :: 0x400;
    // Written with `#dump`.
    DEBUG_DUMP :: 0x10;
    // A procedure type written in a type position (`(int) -> int`): no body, no name.
    TYPE_ONLY :: 0x40;
    // A quick lambda whose body is a block.
    QUICK_IN_BLOCK_FORM :: 0x800;
    // A procedure the compiler wrote itself, with no source of its own. Every header jaic
    // reports comes from source or from an instance of a polymorphic one, so it never sets this.
    COMPILER_GENERATED :: 0x80000;
    CPP_METHOD :: 0x1000;
    NO_CALL :: 0x2000;
    // Written with `#expand`.
    MACRO :: 0x4000;
    NO_DEBUG :: 0x8000;
    // The program's entry point.
    ENTRY_POINT :: 0x10000;
    SYMMETRIC :: 0x40000;
    ENTRY_POINT_HOOK :: 0x100000;
    // Written with `#compile_time`.
    SYNTACTICALLY_MARKED_AS_COMPILE_TIME :: 0x200000;
    // Written with `#compiler`.
    SYNTACTICALLY_MARKED_AS_COMPILER :: 0x400000;
    // Written with `inline` or `no_inline`.
    SYNTACTICALLY_MARKED_AS_INLINE_YES :: 0x1000000;
    SYNTACTICALLY_MARKED_AS_INLINE_NO :: 0x2000000;
}

// A procedure type.
// Sources: [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 1:43:39], [@weirdbirds/jay_ecs, system.jai:245], [@thegag96/jai-egl, modules/EGL/module.jai:23]
Type_Info_Procedure :: struct {
    using #as info: Type_Info;
    argument_types: [] *Type_Info;
    return_types: [] *Type_Info;
    procedure_flags: Procedure_Flags;
}

// Flags of an enum type. `FLAGS` marks an `enum_flags`.
// Sources: [@tsoding/markut, jai/modules/jaison/typed.jai:411], [@ivo-balbaert/the_way_to_jai, examples/16/16.3_enum_specified.jai:21], [@rluba/jaison, typed.jai:411]
Enum_Type_Flags :: enum_flags u16 {
    // The members are bit flags (`enum_flags`).
    FLAGS :: 0x1;
    // The enum was declared `#complete`: a `switch` over it must name every member.
    COMPLETE :: 0x2;
    // The enum was declared `#specified`: every member has the value it was written with.
    SPECIFIED :: 0x4;
}

// An enum type. `names[i]` has the value `values[i]`.
// Sources: [@jblow-stream-2025-03-25-working-packaging-errors-gamepad-playability, 0:35:01], [@jblow-2017-10-04-compiler-debugging, 0:54:06], [@rluba/jai-postgres, module.jai:485]
Type_Info_Enum :: struct {
    using #as info: Type_Info;
    name: string;
    internal_type: *Type_Info_Integer;
    names: [] string;
    values: [] s64;
    enum_type_flags: Enum_Type_Flags;
}

// Properties of a struct set by its declaration. These are the bits written as directives, plus `UNION` and the tag of a
// tagged union.
// Sources: [@kujukuju/contiguousjsonjai, reader.jai:1179], [@sjorsdonkers/toml-jai, src/deserialize.jai:144], [@drshapeless/json-parser, module.jai:659]
Struct_Textual_Flags :: enum_flags u32 {
    UNION :: 0x2;
    NO_PADDING :: 0x4;
    TYPE_INFO_NONE :: 0x8;
    TYPE_INFO_NO_SIZE_COMPLAINT :: 0x10;
    TYPE_INFO_PROCEDURES_ARE_VOID_POINTERS :: 0x20;
    UNION_IS_TAGGED :: 0x40;
}

// Properties of a struct the compiler works out.
// Sources: [@jblow-stream-2026-02-07-slow-day-lets-get-it-done, 0:55:54], [@jblow-stream-2025-03-17-documentholio, 1:36:38], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:08:42]
Struct_Nontextual_Flags :: enum_flags u32 {
    // Every member is initialized with `---`.
    ALL_MEMBERS_UNINITIALIZED :: 0x40;
    // A struct with parameters, before they are given values.
    POLYMORPHIC :: 0x100;
}

// Flags of a struct type. `LOCAL` marks a struct declared inside a procedure, a block or another
// struct.
// Sources: [@jblow-stream-2026-03-21-compiler-bit-then-game-debugging, 0:48:17], [@jblow-stream-2026-02-07-slow-day-lets-get-it-done, 0:55:54], [@jblow-stream-2025-03-17-documentholio, 1:36:38]
Struct_Status_Flags :: enum_flags u32 {
    // Declared inside a procedure, a block or another struct.
    LOCAL :: 0x4;
}

// A struct or union type. `members` holds the fields and the constants declared in the body, in declaration order.
// Sources: [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:40:36], [@tsoding-daily-2026-01-20-type-reflections-jai, 0:40:44], [@demonkingswarn/dix, stb_c_lexer/macos.jai:130]
Type_Info_Struct :: struct {
    using #as info: Type_Info;
    name: string;
    // The values a polymorphic struct was made with, one entry per parameter.
    specified_parameters: [] Type_Info_Struct_Member;

    status_flags: Struct_Status_Flags;
    nontextual_flags: Struct_Nontextual_Flags;
    textual_flags: Struct_Textual_Flags;
    alignment: s32;

    members: [] Type_Info_Struct_Member;
    // The parameters of a polymorphic struct, as declared.
    parameters: [] Type_Info_Struct_Member;
    notes: [] string;

    // Sets a value of the struct to its default.
    initializer: (*void) #no_context;
    // The unspecialised struct a polymorphic instance was made from.
    polymorph_source_struct: *Type_Info_Struct;

    // Holds the values of constant members and specified parameters; `offset_into_constant_storage` indexes into it.
    constant_storage: [] u8;
    // Pairs the members of a tagged union with the tag value that selects them.
    tagged_union_bindings: [] Type_Info_Tagged_Union_Binding;
}

// One field, or one constant, of a struct.
// Sources: [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:40:42], [@jblow-stream-2021-07-21-discussion-about-notes, 1:23:06], [@valigo-2026-05-19-world-not-ready-jai, 0:21:06]
Type_Info_Struct_Member :: struct {
    name: string;
    type: *Type_Info;
    // Where the field lives in a value of the struct; -1 for a constant.
    offset_in_bytes: s64;
    flags: Flags;
    // Where a constant's value starts in the struct's `constant_storage`; -1 when it has none.
    offset_into_constant_storage: s64 = -1;
    notes: [] string;

    Flags :: enum_flags u32 {
        // A constant declared in the struct body, not a field.
        CONSTANT :: 0x1;
        IMPORTED :: 0x2;
        USING :: 0x4;
        // A procedure member of a struct marked `#type_info_procedures_are_void_pointers`, shown as `*void`.
        PROCEDURE_WITH_VOID_POINTER_TYPE_INFO :: 0x8;
        AS :: 0x10;
        OVERLAY :: 0x20;
    }
}

// Selects a member of a tagged union: the member at `member_index` is the one in use when the tag equals `constant_value`.
// Sources: [@stuart-mouse/jai-reflect, tagged_union.jai:372], [@ostef/vk-engine, Source/Core/utils.public.jai:382], [@sjorsdonkers/toml-jai, src/deserialize.jai:163]
Type_Info_Tagged_Union_Binding :: struct {
    constant_value: u64;
    member_index: s32;
}

// A type made with `#type,distinct` or `#type,isa`.
// Sources: [@corruptmemory/jai-wayland, modules/wayland/marshal.jai:156], [@electro593/jai-json, modules/Cast_JSON.jai:911], [@weirdbirds/jay_ecs, system.jai:181]
Type_Info_Variant :: struct {
    using #as info: Type_Info;
    name: string;
    variant_of: *Type_Info;
    variant_flags: Flags;

    // How the variant relates to its base type. `ISA` means a value of the variant may be used where the base type is expected.
    Flags :: enum_flags u32 {
        DISTINCT :: 0x1;
        ISA :: 0x2;
    }
}
