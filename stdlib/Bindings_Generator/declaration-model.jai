// The generator's model of declarations and the expressions they contain.

// Where a declaration or comment came from.
Location :: struct {
    file: CXFile;
    line: u32;
    column: u32;
}

Comment :: struct {
    location: Location;
    text: string;
}

// Base of everything that has a `C_Kind`. Cast to the type the kind names to reach the rest of the node.
Expression :: struct {
    kind: C_Kind;
}

Literal :: struct {
    #as using _expression: Expression;
    kind = .LITERAL;

    literal_kind: enum int {
        NULL :: 0;
        INTEGER :: 1;
        UNSIGNED_INTEGER :: 2;
        FLOAT :: 3;
        STRING :: 4;
        RAW_CPP_TOKENS :: 5;
        ENUM :: 6;
        MACRO :: 7;
        IDENTIFIER :: 8;
    };

    // Which member is valid depends on `literal_kind`.
    union {
        int_value: s64;
        uint_value: u64;
        float_value: float64;
        string_value: string;
        macro_value: Macro_Value;
        struct {
            enum_type: *Enum;
            enum_value: *Declaration;
        }
        identifier: *Declaration;
    }

    raw_value: string;
    template_instantiation_params: [..] *Expression;
    location: Location;
}

// The tokens of a macro's replacement list.
Macro_Value :: struct {
    tokens: [] CXToken;
}

Unary_Operator :: struct {
    #as using _expression: Expression;
    kind = .UNARY_OPERATOR;

    op: string;
    child: *Expression;
}

Binary_Operator :: struct {
    #as using _expression: Expression;
    kind = .BINARY_OPERATOR;

    op: string;
    lhs: *Expression;
    rhs: *Expression;
}

Struct_Literal :: struct {
    #as using _expression: Expression;
    kind = .STRUCT_LITERAL;

    type_name: string;
    values: [] *Expression;
}

Paren_Expression :: struct {
    #as using _expression: Expression;
    kind = .PAREN_EXPRESSION;

    child: *Expression;
}

// A named entity of the input: a variable, argument, field, macro or the base of a more specific kind.
Declaration :: struct {
    #as using _expression: Expression;
    kind = .DECLARATION;

    location: Location;
    // The name in the source.
    name: string;
    // The name to print, after renaming.
    output_name: string;
    // The name last printed.
    outputted_jai_name: string;
    type: *CType;
    // The initial value, for constants and default arguments.
    expression: *Expression;
    parent: *Declaration;
    should_unwrap: bool;

    bitfield_width := -1;
    bit_offset_in_parent := -1;
    field_alignment := 0;
    explicit_field_alignment := 0;

    // For macros: whether the macro is known to become a constant.
    macro_value_result: enum {
        NEEDS_CHECKING;
        KEEP;
        DISCARD;
    };

    storage_class: CX_StorageClass = .None;
    decl_flags: Declaration_Flags;
    using_except: string;
    comment: Comment;
    library: *Library_Info;
    foreign_name: string;
    size_condition_type: *CType;
}

Function :: struct {
    #as using declaration: Declaration;
    kind = .FUNCTION;

    deleting_foreign_name: string;
    base_foreign_name: string;
    flags: Function_Flags;

    Function_Flags :: enum_flags {
        VIRTUAL;
        PURE_VIRTUAL;
    }
}

Typedef :: struct {
    #as using declaration: Declaration;
    kind = .TYPEDEF;

    unwrap: bool;
    flags: Typedef_Flags;

    Typedef_Flags :: enum_flags {
        ISA;
        DISTINCT;
    }
}

Enum :: struct {
    #as using declaration: Declaration;
    kind = .ENUM;

    enumerates: [..] *Declaration;
    flags: Enum_Flags;

    Enum_Flags :: enum_flags {
        IS_ENUM_FLAGS;
        VALUES_IN_HEX;
        MIMIC_SPACING;
        ALIAS_ORIGINAL_NAMES;
    }
}

// A run of adjacent C bitfield members, printed as one integer field.
Bitfield :: struct {
    #as using declaration: Declaration;
    kind = .BITFIELD;

    members: [..] *Declaration;
    alignment_type: *CType;
    flags: Flags;

    Flags :: enum_flags u8 {
        GENERATE_HELPERS;
        LAYOUT_UNIT;
    }
}

// Progress of collecting the bitfield members of a struct.
Bitfield_Status :: struct {
    parent: *Struct;
    bitfield: *Bitfield;
    first_decl: *Declaration;
}

// Puts `declaration` in the place of `place` when the members of a struct are printed.
Declaration_Overlay :: struct {
    place: *Declaration;
    declaration: *Declaration;
}

Struct :: struct {
    #as using declaration: Declaration;
    kind = .STRUCT;

    metadata: [..] *Declaration;
    parents: [..] *Declaration;
    virtual_functions: [..] *Function;
    declarations: [..] *Declaration;
    template_type_params: [..] *Declaration;
    overlays: [..] Declaration_Overlay;
    primary_field: *Declaration;
    flags: Flags;

    Flags :: enum_flags {
        NONE;
        IS_ANON;
        IS_ANON_INLINE_TYPE;
        IS_UNION;
        HAS_CONSTRUCTOR;
        HAS_COPY_CONSTRUCTOR;
        HAS_MOVE_CONSTRUCTOR;
        HAS_DESTRUCTOR;
        NO_STRUCT_CHECKS;
        MIMIC_SPACING;
        OBJC_PROTOCOL;
        OBJC_INTERFACE;
        OBJC_CATEGORY;
        IS_RAW;
        IS_ABSTRACT;
        IS_VTABLE;
        MAY_HAVE_SUBCLASS;
    }
}

// Layout and vtable facts about a struct that are computed while printing it.
Struct_Extra_Info :: struct {
    vtable: [..] *Function;
    vtable_struct: *Struct;
    vtable_pointer_declaration: *Declaration;
    vtable_parent: *Struct;
    vtable_parent_info: *Struct_Extra_Info;
    vtable_parent_declaration: *Declaration;
    padding_declaration: *Declaration;
    largest_natural_alignment: int;
    struct_alignment: int;
    has_field: bool;
    has_nonzero_sized_field: bool;
    explicit_layout: bool;
    inherits_from_template: bool;
    modified_declarations: [..] *Declaration;
    all_scope_declarations: [..] *Declaration;
    referenced_type_names: [..] string;
    raw_struct: *Struct;
}

Namespace :: struct {
    #as using declaration: Declaration;
    kind = .NAMESPACE;

    flags: Flags;

    Flags :: enum_flags u8 {
        FLATTEN :: 0x01;
        IS_EMPTY :: 0x02;
    }

    declarations: [..] *Declaration;
}

// A scope holding declarations: the global scope or a nested one.
Block :: struct {
    parent: *Block;
    members: [..] *Declaration;
}

// Stands in for the layout of a struct that cannot be computed, such as a template or a forward declaration.
// Compare against `*struct_extra_info_unknown`; never modify it.
struct_extra_info_unknown: Struct_Extra_Info;
