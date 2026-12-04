// Type information: what the compiler records about each type, and the flag sets it uses.
//
// Every `Type_Info` begins with the same two fields, so a `*Type_Info` can be cast to the record named by its `type`
// tag. The compiler fills the records in by member name; the debugger visualizers read them by the byte offsets listed in
// `editors/debugger/jai_values.py`.

// Which kind of type a `Type_Info` describes, and so which record follows the header.
// Sources: [@code-101, module.jai:69], [@code-335, module.jai:82], [@code-405, jai/modules/jaison/typed.jai:41]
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
    VARIANT :: 18;
}

// The header of every type record. `runtime_size` is the size in bytes of a value of the type, or -1 while a struct is
// still being laid out.
// Sources: [@code-101, module.jai:25], [@code-335, custom_type_handling.jai:1], [@code-405, jai/modules/jaison/typed.jai:39]
Type_Info :: struct {
    type: Type_Info_Tag;
    runtime_size: s64;
}

// An integer type; `signed` is false for `u8` and the other unsigned types.
// Sources: [@code-335, module.jai:83], [@code-405, jai/modules/jaison/typed.jai:376], [@code-370, wrapper.jai:303]
Type_Info_Integer :: struct {
    using #as info: Type_Info;
    signed: bool;
}

// Type information for a floating-point type.
// Sources: [@code-116, module.jai:387], [@code-155, otherModules/Dynamic_Callback/utils.jai:284], [@code-39, src/config.jai:137]
Type_Info_Float :: struct {
    using #as info: Type_Info;
}

// Type information for the `string` type.
// Sources: [@code-232, module.jai:358], [@code-306, any.jai:366], [@code-338, network_messages.jai:95]
Type_Info_String :: struct {
    using #as info: Type_Info;
}

// A pointer type. `null`'s type points to `void`.
// Sources: [@code-405, jai/modules/jaison/typed.jai:122], [@code-220, reader.jai:1192], [@code-414, system.jai:511]
Type_Info_Pointer :: struct {
    using #as info: Type_Info;
    pointer_to: *Type_Info;
}

// An array type: `[N] T`, `[] T` or `[..] T`.
// Sources: [@code-335, module.jai:424], [@code-405, jai/modules/jaison/typed.jai:75], [@code-220, reader.jai:1167]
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
// Sources: [@code-393, modules/EGL/module.jai:27]
Procedure_Flags :: enum_flags u32 {
    // The body is defined outside this program (`#elsewhere`, `#foreign`).
    ELSEWHERE :: 0x1;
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
    // Sources: [@code-158, examples/parser_tokens_test.jai:13513], [@code-355, first.jai:337]
    QUICK :: 0x400;
    // A procedure the compiler wrote itself, with no source of its own. Every header jaic
    // reports comes from source or from an instance of a polymorphic one, so it never sets this.
    // Sources: [@code-391, Build.jai:73], [@code-282, main.jai:133], [@code-355, first.jai:335]
    COMPILER_GENERATED :: 0x80000;
    CPP_METHOD :: 0x1000;
    NO_CALL :: 0x2000;
    // Written with `#expand`.
    MACRO :: 0x4000;
    NO_DEBUG :: 0x8000;
    // The program's entry point.
    ENTRY_POINT :: 0x10000;
    SYMMETRIC :: 0x40000;
    // Written with `#compiler`.
    SYNTACTICALLY_MARKED_AS_COMPILER :: 0x400000;
    // Written with `inline` or `no_inline`.
    SYNTACTICALLY_MARKED_AS_INLINE_YES :: 0x1000000;
    SYNTACTICALLY_MARKED_AS_INLINE_NO :: 0x2000000;
}

// A procedure type.
// Sources: [@code-414, system.jai:245], [@code-393, modules/EGL/module.jai:23], [@code-176, examples/17/17.14_reflection_procedure.jai:8]
Type_Info_Procedure :: struct {
    using #as info: Type_Info;
    argument_types: [] *Type_Info;
    return_types: [] *Type_Info;
    procedure_flags: Procedure_Flags;
}

// Flags of an enum type. `FLAGS` marks an `enum_flags`.
// Sources: [@code-405, jai/modules/jaison/typed.jai:411], [@code-337, typed.jai:411], [@code-329, module.jai:185]
Enum_Type_Flags :: enum_flags u16 {
    // The members are bit flags (`enum_flags`).
    FLAGS :: 0x1;
    // The enum was declared `#complete`: a `switch` over it must name every member.
    COMPLETE :: 0x2;
    // The enum was declared `#specified`: every member has the value it was written with.
    SPECIFIED :: 0x4;
}

// An enum type. `names[i]` has the value `values[i]`.
// Sources: [@code-335, module.jai:485], [@code-405, jai/modules/jaison/typed.jai:189], [@code-370, wrapper.jai:554]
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
// Sources: [@code-220, reader.jai:1179], [@code-360, src/deserialize.jai:144], [@code-116, module.jai:659]
Struct_Textual_Flags :: enum_flags u32 {
    UNION :: 0x2;
    NO_PADDING :: 0x4;
    TYPE_INFO_NONE :: 0x8;
    TYPE_INFO_NO_SIZE_COMPLAINT :: 0x10;
    TYPE_INFO_PROCEDURES_ARE_VOID_POINTERS :: 0x20;
    UNION_IS_TAGGED :: 0x40;
}

// Properties of a struct the compiler works out.
Struct_Nontextual_Flags :: enum_flags u32 {
    // Every member is initialized with `---`.
    ALL_MEMBERS_UNINITIALIZED :: 0x40;
    // A struct with parameters, before they are given values.
    POLYMORPHIC :: 0x100;
}

// Flags of a struct type. `LOCAL` marks a struct declared inside a procedure, a block or another
// struct.
Struct_Status_Flags :: enum_flags u32 {
    // Declared inside a procedure, a block or another struct.
    LOCAL :: 0x4;
}

// A struct or union type. `members` holds the fields and the constants declared in the body, in declaration order.
// Sources: [@code-101, stb_c_lexer/macos.jai:130], [@code-335, module.jai:236], [@code-272, code/archive/jai_alignment_bug_report/main.jai:11]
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
// Sources: [@code-101, stb_c_lexer/macos.jai:131], [@code-335, module.jai:229], [@code-405, jai/modules/jaison/module.jai:71]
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
// Sources: [@code-360, src/deserialize.jai:163], [@code-383, tagged_union.jai:372]
Type_Info_Tagged_Union_Binding :: struct {
    constant_value: u64;
    member_index: s64;
}

// Flags of a type variant. `DISTINCT` marks a `#type,distinct` and `ISA` a `#type,isa`.
Type_Info_Variant_Flags :: enum_flags u32 {
    DISTINCT :: 0x1;
    // Declared with `#type,isa`: a value of the type may be used where the base type is expected.
    ISA :: 0x2;
}

// A type made with `#type,distinct` or `#type,isa`.
// Sources: [@code-414, system.jai:181], [@code-307, utils.jai:134], [@code-176, examples/26/26.21_type_variants.jai:20]
Type_Info_Variant :: struct {
    using #as info: Type_Info;
    name: string;
    variant_of: *Type_Info;
    variant_flags: Type_Info_Variant_Flags;
}
