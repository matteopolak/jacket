// A declaration in the model: a variable, field, argument or enum value. The other declaration records
// extend it, so a pointer to any of them can be used as a `*Declaration`.
//
// `name` is the spelling in the header and `output_name` the name written to the Jai file. Visitors change
// `output_name`, `decl_flags` and the types.
// Sources: [@apilatosba/vulkanjaiimguibackend, generate.jai:392], [@orangelightning219/jai-modules, assimp/generate.jai:75], [@tracemyers/big-mango, modules/ImGui_VulkanWin32/generate.jai:274]
Declaration :: struct {
    kind: C_Kind;
    name: string;
    output_name: string;
    parent: *Declaration;
    location: Location;
    comment: Notes.Note;
    decl_flags: Declaration_Flags;

    type: *CType;
    expression: *Expression; // The initializer or default value.
    size_condition_type: *CType; // Declared under `if size_of(type) == ...`.
    storage_class: CX_StorageClass;

    foreign_name: string; // The linker symbol of a function.
    library: *Library_Info;
    outputted_jai_name: string;
    using_except: string; // Names a member that a `using` declaration does not bring in.

    bit_offset_in_parent := -1;
    bitfield_width := -1; // Negative when the field is not a bitfield.
    field_alignment: s64;
    explicit_field_alignment: s64; // Written as `#align`.

    macro_value_result: Macro_Value_Result;
    should_unwrap: bool; // A macro whose value stands in for its uses.
}

// A struct, union or class, or an Objective-C interface, protocol or category.
// Sources: [@gufnz/jai, oldModules/Thekla_Atlas/generate.jai:184], [@apilatosba/vulkanjaiimguibackend, generate.jai:342], [@kujukuju/jaisteamworks, generate.jai:179]
Struct :: struct {
    #as using declaration: Declaration;
    flags: Flags;

    declarations: [..] *Declaration;
    parents: [..] *Declaration;
    template_type_params: [..] *Declaration;
    virtual_functions: [..] *Function;
    metadata: [..] *Declaration; // Generated declarations, such as the vtable struct.
    overlays: [..] Declaration_Overlay;
    primary_field: *Declaration; // The field that fixes the layout of an otherwise empty struct; null for most.

    Flags :: enum_flags u32 {
        IS_UNION;
        IS_ANON;
        IS_ANON_INLINE_TYPE;
        IS_ABSTRACT;
        IS_VTABLE;
        IS_RAW;
        NO_STRUCT_CHECKS;
        HAS_CONSTRUCTOR;
        HAS_COPY_CONSTRUCTOR;
        HAS_MOVE_CONSTRUCTOR;
        HAS_DESTRUCTOR;
        OBJC_INTERFACE;
        OBJC_PROTOCOL;
        OBJC_CATEGORY;
        // Another record inherits from this one. The generator embeds the base or repeats its fields in the
        // derived record, so clearing the flag does not change the output.
        MAY_HAVE_SUBCLASS;
    }
}

// An enum. `flags` say how it is written, and `enumerates` are its values.
// Sources: [@murky15/codebase, code/archive/gameboy/extra_modules/sdl3/generate.jai:110], [@irvingwash/metal, modules/Dear_ImGui/generate.jai:138], [@arjenwitteveen/jai-midi, generate.jai:125]
Enum :: struct {
    #as using declaration: Declaration;
    flags: Flags;
    enumerates: [..] *Declaration;

    Flags :: enum_flags u8 {
        IS_ENUM_FLAGS; // Written as `enum_flags`.
        ALIAS_ORIGINAL_NAMES; // The unstripped value names are also written, as constants.
        VALUES_IN_HEX;
        MIMIC_SPACING; // The blank lines of the header between the values are kept.
    }
}

// A `typedef` or `using` alias. The aliased type is `type`.
// Sources: [@ziedbha/jai-timelinefx, generate.jai:224], [@zexyp/ruckus, modules/jai-vulkan/generate.jai:151], [@wrapperup/jai-vulkan, generate.jai:155]
Typedef :: struct {
    #as using declaration: Declaration;
    flags: Flags;
    // Whether the alias is written as the type it names wherever it is used. A visitor sets it, usually with
    // `OMIT_FROM_OUTPUT` so that the alias itself is not written either. The aliases that `typedef_prefixes_to_unwrap`
    // names are not in the model at all.
    unwrap: bool;
    // Types whose values the alias takes as its own bits, written as `#from(...)` after the type
    // (docs/spec/extensions/distinct-type-extensions.md). Only an `ISA` or `DISTINCT` alias has them.
    from: [] string;

    Flags :: enum_flags u8 {
        ISA; // Written as `#type,isa`.
        DISTINCT; // Written as `#type,distinct`.
    }
}

// A C++ namespace. `flags` say how it is written, and `declarations` are its members.
// Sources: [@kujukuju/jaisteamworks, generate.jai:203], [@kujukuju/jaigamenetworkingsockets, generate.jai:168]
Namespace :: struct {
    #as using declaration: Declaration;
    flags: Flags;
    declarations: [..] *Declaration;

    Flags :: enum_flags u8 {
        FLATTEN; // Its members are written in the enclosing scope.
        IS_EMPTY; // No member is written.
    }
}

// A function, method, constructor or destructor. Its signature is `type.type_of_function`.
// Sources: [@irvingwash/metal, modules/Dear_ImGui/generate.jai:226], [@unnabbo/no_api, modules/vulkan/generate.jai:202], [@tracemyers/big-mango, modules/ImGui_VulkanWin32/generate.jai:235]
Function :: struct {
    #as using declaration: Declaration;
    flags: Flags;

    Flags :: enum_flags u8 {
        VIRTUAL;
        PURE_VIRTUAL;
    }
}

// A constant. Which of the value fields is set follows `literal_kind`.
// Sources: [@shadowcurse/tempest, vulkan_bindings_gen.jai:141], [@unnabbo/no_api, modules/slang/generate.jai:55], [@tracemyers/big-mango, modules/Vulkan_With_VMA/generate.jai:244]
Literal :: struct {
    #as using expression: Expression;
    kind = .LITERAL;

    literal_kind: Literal_Kind;
    int_value: s64;
    uint_value: u64;
    float_value: float64;
    string_value: string;
    raw_value: string;
    identifier: *Declaration;
    enum_type: *Enum;
    enum_value: *Declaration;
    macro_value: Macro_Value;
    template_instantiation_params: [..] *Expression;
}

#scope_module

// A member that shares its storage with another one: `declaration` is overlaid by `place`.
Declaration_Overlay :: struct {
    declaration: *Declaration;
    place: *Declaration;
}

// A group of adjacent bitfield members stored in one integer.
Bitfield :: struct {
    #as using declaration: Declaration;
    flags: Flags;
    members: [..] *Declaration;
    alignment_type: *CType; // Set when the storage is less aligned than the widest member.

    Flags :: enum_flags u8 {
        GENERATE_HELPERS;
        LAYOUT_UNIT; // Built from the layout of the struct, not from adjacency.
    }
}

// The state of grouping the members of one struct into [Bitfield]s.
Bitfield_Status :: struct {
    parent: *Struct;
    bitfield: *Bitfield; // The open group.
    first_decl: *Declaration; // Its first member.
}

// The declarations at the top of a file, outside any namespace.
Block :: struct {
    members: [..] *Declaration;
}

// A node of an initializer, default value or macro value.
Expression :: struct {
    kind: C_Kind;
    location: Location;
}

// A type used as an expression, as in `sizeof(T)`.
Type_Reference :: struct {
    #as using expression: Expression;
    kind = .TYPE_REFERENCE;

    type: *CType;
}

// A parenthesized expression. `child` is what is inside.
Paren_Expression :: struct {
    #as using expression: Expression;
    kind = .PAREN_EXPRESSION;

    child: *Expression;
}

// `op` is the operator as C spells it.
Unary_Operator :: struct {
    #as using expression: Expression;
    kind = .UNARY_OPERATOR;

    op: string;
    child: *Expression;
}

// A binary operator applied to `lhs` and `rhs`. `op` is the operator as C spells it.
Binary_Operator :: struct {
    #as using expression: Expression;
    kind = .BINARY_OPERATOR;

    op: string;
    lhs: *Expression;
    rhs: *Expression;
}

// An initializer list: one value per member, or per element when `is_array`. Members that the list names are in
// `member_names`, which is empty for a list in order.
Struct_Literal :: struct {
    #as using expression: Expression;
    kind = .STRUCT_LITERAL;

    type_name: string; // The struct the values initialize.
    values: [] *Expression;
    member_names: [] string;
    is_array: bool;
}
