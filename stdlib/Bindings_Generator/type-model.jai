#scope_module
// The documentation comment of a declaration.
//
// `location` is set when the comment stands on lines of its own before the declaration.
Comment :: struct {
    text: string;
    location: Location;
}
#scope_export

// A C or C++ type.
//
// Exactly one of `pointer_to`, `array_element_type`, `type_of_function`, `type_of_struct`, `type_of_enum`,
// `type_of_typedef` and `type_of_declaration` is set for a type that is not a plain number, `void` or
// `bool`. Types with the `SHARED` flag are canonical and must not be changed.
// Sources: [@gufnz/jai, oldModules/Thekla_Atlas/generate.jai:187], [@murky15/codebase, code/archive/gameboy/extra_modules/sdl3/generate.jai:137], [@shadowcurse/tempest, vulkan_bindings_gen.jai:118]
CType :: struct {
    flags: Flags;
    number_flags: Number_Flags;
    size: s64; // In bytes; negative when libclang cannot tell.
    alignment: s64; // In bytes; negative when libclang cannot tell.

    pointer_to: *CType;

    array_element_type: *CType;
    array_element_count: s64; // Negative for an array with no known length.
    array_element_count_expression: *Expression; // Set when the length is not a constant.

    type_of_struct: *Struct;
    type_of_enum: *Enum;
    type_of_typedef: *Typedef;
    type_of_declaration: *Declaration;
    type_of_function: *Function_Type;
    template_instantiation_params: [..] *Expression;

    hardcoded_jai_string: string; // Written instead of a name.
    comment: string;

    Flags :: enum_flags u16 {
        CONST;
        VOLATILE;
        SHARED;
        VOID;
        BOOL;
        REFERENCE; // A C++ reference; the type is then a pointer.
        INSERTED; // A pointer the generator added in place of an array.
    }
}

// The signature of a function: its result, its arguments and how it is declared.
// Sources: [@apilatosba/vulkanjaiimguibackend, generate.jai:384], [@bsalmon842/bs_modules, ImGui_1_9/generate.jai:243], [@tracemyers/big-mango, modules/ImGui_VulkanWin32/generate.jai:266]
Function_Type :: struct {
    return_type: *CType;
    arguments: [..] *Declaration;
    flags: Flags;

    Flags :: enum_flags u32 {
        VARIADIC;
        INLINE;
        CPP_METHOD;
        CONSTRUCTOR;
        DESTRUCTOR;
        COPY_CONSTRUCTOR;
        MOVE_CONSTRUCTOR;
        OBJC_METHOD;
        OBJC_CLASS_METHOD;
        ADD_C_TYPE_DETAILS;
    }
}

#scope_module

// A position in a header file.
Location :: struct {
    file: CXFile;
    line: u32;
    column: u32;
}

// The tokens of a macro's replacement text.
Macro_Value :: struct {
    tokens: [] CXToken;
}

// Tokens libclang produced for a macro, kept until the generator is released.
Token_Info :: struct {
    token_pointer: *CXToken;
    num_tokens: u32;
}

// What the generator knows about the layout of a struct once its members are grouped and its vtable is built.
Struct_Extra_Info :: struct {
    struct_alignment: s64;
    largest_natural_alignment: s64;
    has_field: bool;
    explicit_layout: bool; // The struct is written with `#no_padding`.
    has_nonzero_sized_field: bool;

    // The members to write, in order: bitfields are grouped and generated members are added.
    modified_declarations: [..] *Declaration;
    all_scope_declarations: [..] *Declaration;
    padding_declaration: *Declaration; // Stands in for the storage of a struct that has no fields.
    raw_struct: *Struct;

    // Set for a C++ class with virtual functions.
    vtable: [..] *Function; // One entry per slot, the inherited ones first.
    vtable_struct: *Struct;
    vtable_pointer_declaration: *Declaration;
    vtable_parent: *Struct;
    vtable_parent_info: *Struct_Extra_Info;
    vtable_parent_declaration: *Declaration;
}

// Stands for a struct whose layout is not known: a template, a forward declaration or an Objective-C type.
struct_extra_info_unknown: Struct_Extra_Info;
