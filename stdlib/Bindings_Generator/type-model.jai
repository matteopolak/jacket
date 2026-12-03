// The generator's model of C and C++ types.

// A C type. Which `type_of_*`, `pointer_to`, `array_element_type` or `type_of_function` field is set says what
// kind of type it is; a type with none of them is a plain number, void or bool described by `number_flags`
// and `flags`. Types are shared: do not modify one that came from `shared_type`.
CType :: struct {
    // Set for the built-in types printed as a fixed Jai name.
    hardcoded_jai_string: string;

    pointer_to: *CType;
    type_of_enum: *Enum;
    type_of_typedef: *Typedef;
    type_of_struct: *Struct;
    type_of_declaration: *Declaration;

    array_element_type: *CType;
    // -1 when the array has no known fixed length.
    array_element_count := -1;
    array_element_count_expression: *Expression;

    type_of_function: *Function_Type;

    template_instantiation_params: [..] *Expression;

    // Size in bytes, or the libclang layout error code when it is not known.
    size: s64 = xx CXTypeLayoutError.Invalid;
    // Alignment in bytes, -1 when not known.
    alignment: s64 = -1;

    number_flags: Number_Flags;
    flags: Flags;

    Flags :: enum_flags u8 {
        REFERENCE;
        CONST;
        VOLATILE;
        INSERTED;
        SHARED;
        VOID;
        BOOL;
    }

    comment: string;
}

// The type of a procedure: its arguments and result.
Function_Type :: struct {
    arguments: [..] *Declaration;
    return_type: *CType;
    flags: Flags;

    Flags :: enum_flags {
        ADD_C_TYPE_DETAILS;
        INLINE;
        OBJC_METHOD;
        OBJC_CLASS_METHOD;
        VARIADIC;
        CPP_METHOD;
        CONSTRUCTOR;
        COPY_CONSTRUCTOR;
        MOVE_CONSTRUCTOR;
        DESTRUCTOR;
    }
}

// An expression that names a type, for example as a template argument.
Type_Reference :: struct {
    #as using _expression: Expression;
    kind = .TYPE_REFERENCE;

    type: *CType;
}
