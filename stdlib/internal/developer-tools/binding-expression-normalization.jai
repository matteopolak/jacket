#scope_module

// Returns an array type of the size written in the source of `cur`, in place of the pointer type `type`.
//
// Reads the size from the last child of `cur`: when it is a positive integer literal, the result is a new
// array of that many elements of the pointed-to type. Returns `type` itself when it is not a pointer, no such
// literal is found, or the size is out of range (the last case also logs an error).
maybe_convert_pointer_type_to_fixed_array_type :: (cur: CXCursor, type: *CType) -> *CType {
    if !type || !type.pointer_to return type;

    expression := convert_children_to_expression(cur);
    if !expression || expression.kind != .LITERAL return type;

    literal := cast(*Literal) expression;
    count: s64;

    if literal.literal_kind == .INTEGER count = literal.int_value;
    else if literal.literal_kind == .UNSIGNED_INTEGER {
        if literal.uint_value > 0x7fffffffffffffff {
            log_error("Bindings_Generator: recovered array count exceeds represented range\n");
            return type;
        }

        count = cast(s64) literal.uint_value;
    } else return type;

    if count <= 0 return type;

    if type.pointer_to.size < 0 || type.pointer_to.size > 0x7fffffffffffffff / count {
        log_error("Bindings_Generator: recovered array byte size is unrepresentable\n");
        return type;
    }

    result := binding_new_type();
    result.array_element_type = type.pointer_to;
    result.array_element_count = count;
    result.size = type.pointer_to.size * count;

    return result;
}

// Returns the type that an array parameter of type `type` has in a function signature, and whether it
// changed.
//
// An array with a known size or size expression becomes a new pointer type to it, marked as inserted. An
// array of unknown size is converted through its element type. Any other type, a null type and `va_list` are
// returned unchanged with `changed` false.
maybe_convert_fixed_array_type :: (type: *CType) -> *CType, changed: bool {
    return binding_normalize_array_parameter(type, 0);
}

// Replaces the expression of `decl` with a null literal when it is the integer zero and `decl` is a pointer.
//
// The literal keeps the location and raw text of the original. References and non-pointer types are left
// alone.
maybe_convert_expression_zero_to_null :: (decl: *Declaration) {
    if !decl || !is_zero_int_expression(decl.expression) return;

    type := find_underlying_type(decl.type);
    if !type || !type.pointer_to || type.flags & .REFERENCE || decl.type.flags & .REFERENCE return;

    original := cast(*Literal) decl.expression;
    normalized := create_null_literal();
    normalized.location = original.location;
    normalized.raw_value = original.raw_value;
    decl.expression = cast(*Expression) normalized;
}

#scope_module

binding_new_type :: () -> *CType {
    session := context._bindings_generator_session;
    if session {
        assert(gm_generator_problem().count == 0, "Bindings_Generator: %", gm_generator_problem());
        return Generator_Session.new_owned(session, CType);
    }

    return New(CType);
}

binding_normalize_array_parameter :: (type: *CType, depth: int) -> *CType, bool {
    if !type || is_va_list(type) return type, false;

    if !BE_Traversal.enter(.ARRAY_PARAMETER, type) {
        log_error("Bindings_Generator: cyclic array parameter\n");
        return type, false;
    }

    defer BE_Traversal.leave();

    underlying := find_underlying_type(type);
    if !underlying || !underlying.array_element_type return type, false;

    if underlying.array_element_count >= 0 || underlying.array_element_count_expression {
        generator := gp_current_generator();

        assert(generator != null && (generator.pointer_size > 0), "Bindings_Generator: initialized target pointer size required");
        result := binding_new_type();
        result.pointer_to = type;
        result.flags = .INSERTED;
        result.size = generator.pointer_size;
        result.alignment = generator.pointer_size;

        return result, true;
    }

    element, changed := binding_normalize_array_parameter(underlying.array_element_type, depth + 1);
    if !changed return type, false;

    result := binding_new_type();
    result.* = underlying.*;
    result.flags &= ~CType.Flags.SHARED;
    result.array_element_type = element;

    return result, true;
}
