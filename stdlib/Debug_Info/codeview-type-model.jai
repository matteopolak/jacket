// CodeView type, ID and field-list records (cvinfo.h, LEAF_ENUM_e and the records that follow it). Strings are views into the record's own allocation.

// A type below 0x1000: the index itself says what it is.
Codeview_Builtin :: struct {
    using #as base: Dbg_Codeview_Type = .{ kind = .BUILTIN };

    id: Dbg_Type_Id;
}

// A struct, class or union type: how many fields it has, its properties, the list of fields and its
// size and name.
Codeview_Struct :: struct {
    using #as base: Dbg_Codeview_Type = .{ kind = .STRUCTURE };

    num_fields: u16;
    properties: Struct_Properties;
    field_list: Dbg_Type_Id;
    derived: Dbg_Type_Id;
    vshape: u32;
    size: u64;
    name: string;
    unique_name: string;
}

// An enum type: how many members it has, its properties, its underlying `type`, the list of members
// and its name.
Codeview_Enum :: struct {
    using #as base: Dbg_Codeview_Type;

    num_fields: u16;
    properties: Struct_Properties;
    type: Dbg_Type_Id;
    field_list: Dbg_Type_Id;
    name: string;
    unique_name: string;
}

// An array type of `element_type`, indexed by `index_type`, with its size in bytes and name.
Codeview_Array :: struct {
    using #as base: Dbg_Codeview_Type;

    element_type: Dbg_Type_Id;
    index_type: Dbg_Type_Id;
    size: u64;
    name: string;
}

// A pointer to `type`. `flags` describe the kind of pointer.
Codeview_Pointer :: struct {
    using #as base: Dbg_Codeview_Type;

    type: Dbg_Type_Id;
    flags: u32;
}

// A procedure type: its return type, calling convention, attributes and the list of its argument
// types.
Codeview_Procedure :: struct {
    using #as base: Dbg_Codeview_Type;

    return_type: Dbg_Type_Id;
    calling_convention: u8;
    attributes: u8;
    num_arguments: u16;
    arguments: Dbg_Type_Id;
}

// The type of a member function: like a procedure type, with the class and the type of `this`.
Codeview_Method_Function :: struct {
    using #as base: Dbg_Codeview_Type;

    return_type: Dbg_Type_Id;
    class_type: Dbg_Type_Id;
    this_type: Dbg_Type_Id;
    calling_convention: u8;
    attributes: u8;
    num_arguments: u16;
    arguments: Dbg_Type_Id;
    this_adjuster: s32;
}

// A set of member functions that share a name: how many, the list that holds them and the name.
Codeview_Overloaded_Method :: struct {
    count: u16;
    list_type: Dbg_Type_Id;
    name: string;
}

// One member function: its attributes, its `procedure_type`, its offset in the virtual table and
// its name.
Codeview_Method :: struct {
    attributes: u16;
    procedure_type: Dbg_Type_Id;
    base_offset: u32;
    name: string;
}

// A list of member functions.
Codeview_Method_List :: struct {
    using #as base: Dbg_Codeview_Type;

    elements: [..] Codeview_Method;
}

// A data member of a struct or class: its access, `type`, `offset` and `name`.
Codeview_Member :: struct {
    access: u16;
    type: Dbg_Type_Id;
    offset: u64;
    name: string;
}

// A member of an enum: its access, `value` and `name`.
Codeview_Enumerate :: struct {
    access: u16;
    value: u64;
    name: string;
}

// A type declared inside another: its `type` and `name`.
Codeview_Nested_Type :: struct {
    type: Dbg_Type_Id;
    name: string;
}

// One field-list record. A long list continues in the record `previous` names.
Codeview_List :: struct {
    using #as base: Dbg_Codeview_Type;

    previous: Dbg_Type_Id;
    members: [..] Codeview_Member;
    overloaded_methods: [..] Codeview_Overloaded_Method;
    methods: [..] Codeview_Method;
    enumerates: [..] Codeview_Enumerate;
    nested: [..] Codeview_Nested_Type;
}

// The argument types of a procedure type.
Codeview_Arguments :: struct {
    using #as base: Dbg_Codeview_Type;

    arguments: [] Dbg_Type_Id;
}

// A string in the ID stream: its `id` and the text.
Codeview_String_Id :: struct {
    using #as base: Dbg_Codeview_Type;

    id: u32;
    name: string;
}

// The source file and line where a type is declared.
Codeview_Udt_Source_Line :: struct {
    using #as base: Dbg_Codeview_Type;

    type: Dbg_Type_Id;
    src: Dbg_Type_Id;
    line: u32;
}

// A function ID: the `scope` it is declared in, its `type` and `name`.
Codeview_Function_Id :: struct {
    using #as base: Dbg_Codeview_Type;

    scope: Dbg_Type_Id;
    type: Dbg_Type_Id;
    name: string;
    undocumented: u64;
}

// A name for another type.
Codeview_Alias :: struct {
    using #as base: Dbg_Codeview_Type;

    type: Dbg_Type_Id;
    name: string;
}

// A 128-bit identifier in the Windows GUID layout.
Guid :: struct {
    data1: u32;
    data2: u16;
    data3: u16;
    data4: [8] u8;
}

// A reference to the type server that holds the types: its signature, age and name.
Codeview_Typeserver2 :: struct {
    using #as base: Dbg_Codeview_Type;

    sig70: Guid;
    age: u32;
    name: string;
}

// A type with modifiers such as `const` applied to `type`.
Codeview_Modifier :: struct {
    using #as base: Dbg_Codeview_Type;

    type: Dbg_Type_Id;
    modifier: Modifier_Type;

    Modifier_Type :: enum_flags u16 {
        CONST :: 0x01;
        VOLATILE :: 0x02;
        UNALINGED :: 0x04;
    }
}

// Member access of a field-list record (cvinfo.h, CV_access_e).
Codeview_Access :: enum u16 {
    NONE :: 0;
    PUBLIC :: 3;
}

// Property bits of a class, struct, union or enum record (cvinfo.h, CV_prop_t).
Struct_Properties :: enum_flags u16 {
    PACKED :: 0x0001;
    CTOR :: 0x0002;
    OVLOPS :: 0x0004;
    IS_NESTED :: 0x0008;
    NESTED_TYPES :: 0x0010;
    OP_ASSIGN :: 0x0020;
    OP_CAST :: 0x0040;
    FWDREF :: 0x0080;
    SCOPED :: 0x0100;
    UNIQUE_NAME :: 0x0200;
    SEALED :: 0x0400;
    HFA_OTHER :: 0x1800;
    HFA_FLOAT :: 0x0800;
    HFA_DOUBLE :: 0x1000;
    INTRINSIC :: 0x2000;
    MOCOM_UDT_INTERFACE :: 0xC000;
    MOCOM_UDT_REF :: 0x4000;
    MOCOM_UDT_VALUE :: 0x8000;
}

// Attribute bits of a procedure or method record (cvinfo.h, CV_funcattr_t).
Function_Attributes :: enum_flags u8 {
    CXX_RETURN_UDT :: 0x01;
    CTOR :: 0x02;
    CTOR_V_BASE :: 0x03;
}

// Type indices below 0x1000 (cvinfo.h, CV_SPECIAL and the primitive types).
Codeview_Builtin_Type :: enum {
    NOTYPE :: 0x0000;
    ABS :: 0x0002;
    SEGMENT :: 0x0002;
    VOID :: 0x0003;
    HRESULT :: 0x0008;
    CHAR :: 0x0010;
    SHORT :: 0x0011;
    LONG :: 0x0012;
    QUAD :: 0x0013;
    UCHAR :: 0x0020;
    USHORT :: 0x0021;
    ULONG :: 0x0022;
    UQUAD :: 0x0023;
    FLOAT32 :: 0x0040;
    FLOAT64 :: 0x0041;
    FLOAT16 :: 0x0046;
    S8 :: 0x0068;
    U8 :: 0x0069;
    RCHAR :: 0x0070;
    WCHAR :: 0x0071;
    CHAR16 :: 0x007a;
    CHAR32 :: 0x007b;
    S16 :: 0x0072;
    U16 :: 0x0073;
    S32 :: 0x0074;
    U32 :: 0x0075;
    S64 :: 0x0076;
    U64 :: 0x0077;
    BOOL8 :: 0x0030;
    BOOL16 :: 0x0031;
    BOOL32 :: 0x0032;
    BOOL64 :: 0x0033;
}

// Pointer kinds (cvinfo.h, CV_ptrtype_e).
Codeview_Pointer_Type :: enum u8 {
    NEAR :: 0x00;
    FAR :: 0x01;
    HUGE :: 0x02;
    BASE_SEG :: 0x03;
    BASE_VAL :: 0x04;
    BASE_SEGVAL :: 0x05;
    BASE_ADDR :: 0x06;
    BASE_SEGADDR :: 0x07;
    BASE_TYPE :: 0x08;
    BASE_SELF :: 0x09;
    NEAR32 :: 0x0a;
    FAR32 :: 0x0b;
    _64 :: 0x0c;
}

#scope_file
#import "internal/debug-info-model";
