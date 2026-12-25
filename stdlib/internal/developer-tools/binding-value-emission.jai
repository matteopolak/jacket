#scope_module
#import "Basic";

jai_target_expression_fragment :: (builder: *String_Builder, expression: *Expression, target_type: *CType, scope: *Declaration, hexadecimal: bool, enum_printed: *bool, depth: int) -> bool {
    if !expression return false;
    if !BE_Traversal.enter(.TARGET_EXPRESSION, expression) return false;

    defer BE_Traversal.leave();
    if expression.kind == .LITERAL return jai_literal_fragment(builder, cast(*Literal) expression, target_type, scope, hexadecimal, enum_printed);

    if expression.kind == .TYPE_REFERENCE {
        if target_type && target_type.hardcoded_jai_string != "Type" return false;
        return jai_model_type(builder, (cast(*Type_Reference) expression).type, scope, 0, depth + 1);
    }

    if expression.kind == .STRUCT_LITERAL {
        node := cast(*Struct_Literal) expression;
        target := strip_type(target_type, typedefs = true);
        valid := target_type == null;
        omit_name := false;
        values_of: *Struct;

        if target && target.type_of_struct && !target.pointer_to && !target.array_element_type && !(target.flags & .REFERENCE) {
            record := target.type_of_struct;
            valid = !node.type_name || node.type_name == record.name || node.type_name == record.output_name;
            omit_name = valid;
            values_of = record;
        }

        element := ifx target && node.is_array then target.array_element_type else null;
        if element valid = true;

        return valid && jai_struct_literal_fragment(builder, node, scope, hexadecimal, enum_printed, depth, omit_name, values_of, element);
    }

    if target_type {
        append(builder, "cast(");
        if !jai_model_type(builder, target_type, scope, 0, depth + 1) return false;
        append(builder, ") (");
    }

    if !jai_expression_fragment(builder, expression, scope, hexadecimal, enum_printed, depth + 1) return false;
    if target_type append(builder, ")");

    return !builder.failed;
}

binding_append_token_cast :: (builder: *String_Builder, tokens: [] CXToken, start: int, enumeration: *Enum) -> bool, int {
    if !builder || !gm_tokens_valid(tokens) || start < 0 || start + 2 >= tokens.count return false, -1;
    if !is_token(tokens[start], "(") return false, -1;

    unit := gm_token_unit();
    if !unit return false, -1;

    native := clang_getTokenSpelling(unit, tokens[start + 1]);

    defer clang_disposeString(native);
    identifier := to_string(clang_getCString(native));
    known_type := identifier == "int" || identifier == "void";
    generator := gp_current_generator();

    if !generator return false, -1;

    builtin: *CType;
    if identifier == "char" builtin = generator.type_def_char;
    if identifier == "bool" builtin = generator.type_def_bool;
    if identifier == "float" builtin = generator.type_def_float32;
    if identifier == "double" builtin = generator.type_def_float64;
    if builtin known_type = true;

    alias_found, alias := GM_Table.table_find(*generator.unwrapped_typedefs, identifier);
    if alias_found && alias known_type = true;

    // The typedef the cast names, when it is written as a type of its own.
    named_typedef: *Declaration;

    for declaration: generator.global_scope.members {
        if !declaration || (declaration.name != identifier && declaration.output_name != identifier) continue;
        if declaration.kind == .TYPEDEF || declaration.kind == .STRUCT || declaration.kind == .ENUM known_type = true;
        if declaration.kind == .TYPEDEF && !(declaration.decl_flags & .OMIT_FROM_OUTPUT) named_typedef = declaration;
    }

    if !known_type return false, -1;

    found, _name, type, parent_enum := find_and_check_macro_identifier(identifier, enumeration, true);

    if builtin {
        found = true;
        type = builtin;
    }

    if !found || !type || parent_enum return false, -1;

    index := start + 2;
    stars := 0;

    while index < tokens.count && is_token(tokens[index], "*") {
        stars += 1;
        index += 1;
    }

    function_pointer := false;

    if index < tokens.count && is_token(tokens[index], "(") {
        index += 1;
        function_stars := 0;

        while index < tokens.count && is_token(tokens[index], "*") {
            function_stars += 1;
            index += 1;
        }

        if !function_stars || index + 1 >= tokens.count || !is_token(tokens[index], ")") || !is_token(tokens[index + 1], "(") return false, -1;

        index = find_closing_paren_token_index(tokens, index + 2);
        if index < 0 return false, -1;

        index += 1;
        function_pointer = true;
    }

    if index >= tokens.count || !is_token(tokens[index], ")") return false, -1;
    if !stars && !function_pointer && enumeration && is_same_type(type, enumeration.type) return true, index;

    fragment: String_Builder;

    defer free_buffers(*fragment);
    underlying := strip_type(type, typedefs = true, enums = true);
    // The operand is `-` or `~` after any opening parentheses: `(unsigned) (-1)` keeps the low bits of -1.
    operand := index + 1;

    while operand < tokens.count && is_token(tokens[operand], "(") operand += 1;

    negated := operand < tokens.count && (is_token(tokens[operand], "-") || is_token(tokens[operand], "~"));
    integer_target := !stars && !function_pointer && underlying && underlying.number_flags != 0 && !(underlying.number_flags & .FLOAT);
    truncate := negated && (integer_target || stars > 0 || function_pointer || (underlying && underlying.pointer_to != null));

    // An integer cast of another cast, as in `(ULONG_PTR) ((LONG) 0x80000001)`, converts what the inner one wrapped.
    if integer_target && operand + 2 < tokens.count && operand > index + 1 && is_token(tokens[operand + 1], ")") {
        inner := clang_getTokenKind(tokens[operand]);
        after := clang_getTokenKind(tokens[operand + 2]);

        if (inner == .Keyword || inner == .Identifier) && (after == .Literal || after == .Identifier || is_token(tokens[operand + 2], "(")) truncate = true;
    }

    // A literal beyond the range of the integer type wraps, as `(int) 0x80000001` does.
    if integer_target && operand < tokens.count {
        spelling := clang_getTokenSpelling(unit, tokens[operand]);

        defer clang_disposeString(spelling);
        if integer_literal_exceeds(to_string(clang_getCString(spelling)), underlying) truncate = true;
    }

    append(*fragment, ifx truncate then "cast,trunc(" else "cast(");

    if function_pointer {
        if !jai_model_type(*fragment, generator.type_def_ptr_void, null, 0, 0) return false, -1;
    } else {
        for 0..stars - 1 append(*fragment, "*");

        // A procedure type named by a typedef keeps its name, not the procedure type it stands for.
        if named_typedef && !stars && writes_procedure_type(type) {
            if !jai_named_type(*fragment, named_typedef, null, 0) return false, -1;
        } else {
            if !jai_model_type(*fragment, type, null, 0, 0) return false, -1;
        }
    }

    append(*fragment, ") ");
    if fragment.failed return false, -1;

    text := builder_to_string(*fragment);

    defer free(text);
    append(builder, text);

    return !builder.failed, index;
}

// Whether the C integer literal `text` has a value that `type`, an integer type, cannot hold.
integer_literal_exceeds :: (text: string, type: *CType) -> bool {
    digits := text;
    base: u64 = 10;

    if digits.count > 2 && digits[0] == #char "0" && (digits[1] == #char "x" || digits[1] == #char "X") {
        base = 16;
        digits = slice(digits, 2, digits.count - 2);
    }

    value: u64;
    seen := false;

    for c: digits {
        digit: u64;

        if c >= #char "0" && c <= #char "9" digit = cast(u64) (c - #char "0");
        else if base == 16 && c >= #char "a" && c <= #char "f" digit = cast(u64) (c - #char "a" + 10);
        else if base == 16 && c >= #char "A" && c <= #char "F" digit = cast(u64) (c - #char "A" + 10);
        else if seen && (c == #char "u" || c == #char "U" || c == #char "l" || c == #char "L") break;
        else return false;

        if value > (0xffffffffffffffff - digit) / base return false;

        value = value * base + digit;
        seen = true;
    }

    if !seen || type.size >= 8 return false;

    bits := type.size * 8;
    if type.number_flags & .SIGNED bits -= 1;

    return value > (cast(u64) 1 << bits) - 1;
}

commit_value_fragment :: (destination: *String_Builder, fragment: *String_Builder, valid: bool) {
    if !destination || !valid || fragment.failed {
        log_error("Bindings_Generator: unsupported or malformed literal/expression model\n");
        if destination destination.failed = true;
        return;
    }

    text := builder_to_string(fragment);

    defer free(text);
    append(destination, text);
}

integer_emission_bytes :: (target: *CType) -> s64 {
    base := strip_type(target, typedefs = true, enums = true);
    bytes: s64 = 8;

    if base bytes = base.size;

    assert(bytes == 1 || bytes == 2 || bytes == 4 || bytes == 8, "unsupported integer emission width");

    return bytes;
}

emit_integer_bits :: (builder: *String_Builder, value: u64, bytes: s64, signed: bool, hexadecimal: bool) {
    mask: u64 = 0xffffffffffffffff;
    if bytes < 8 mask = ((cast(u64) 1) << (bytes * 8)) - 1;

    bits := value & mask;
    if signed && (bits & ((cast(u64) 1) << (bytes * 8 - 1))) != 0 {
        append(builder, "-");
        magnitude := (~bits & mask) + 1;
        cpp_unsigned(builder, magnitude, hexadecimal);
    } else cpp_unsigned(builder, bits, hexadecimal);
}

// Returns whether `type`, once typedefs are looked through, is a pointer to a one-byte character.
binding_char_pointer :: (type: *CType) -> bool {
    pointee := strip_type(type.pointer_to, typedefs = true);

    return pointee != null && pointee.pointer_to == null && (pointee.number_flags & .CHAR) != 0 && pointee.size == 1;
}

jai_literal_fragment :: (builder: *String_Builder, literal: *Literal, target: *CType, scope: *Declaration, hexadecimal: bool, enum_printed: *bool) -> bool { // jailint: allow(cognitive_complexity)
    if !literal return false;
    if !BE_Traversal.enter(.LITERAL, literal) return false;

    defer BE_Traversal.leave();

    if literal.literal_kind == .RAW_CPP_TOKENS {
        append(builder, literal.raw_value);
        return !builder.failed;
    }

    numeric := literal.literal_kind == .INTEGER || literal.literal_kind == .UNSIGNED_INTEGER || literal.literal_kind == .FLOAT;
    base := strip_type(target, typedefs = true, enums = true);
    nominal := strip_type(target, typedefs = true);

    // `null` converts to every pointer type, so it is written without a cast.
    if base && base.pointer_to && literal.literal_kind == .NULL target = null;

    // A value for a member of a template parameter's type, `Size size = 0;`, takes that type where the template is applied.
    if base && base.type_of_declaration && base.type_of_declaration.decl_flags & .TEMPLATE && numeric target = null;

    // Decimal spellings beyond the signed range do not read back as unsigned; wide targets keep
    // their decimal payload.
    if literal.literal_kind == .UNSIGNED_INTEGER && literal.uint_value > 0x7fffffffffffffff && !binding_wide_integer_type(base) hexadecimal = true;

    if literal.literal_kind == .MACRO {
        enumeration: *Enum;
        if nominal enumeration = nominal.type_of_enum;
        if !enumeration && scope && scope.kind == .ENUM enumeration = cast(*Enum) scope;

        text, valid, _reason := gme_macro_text(literal.macro_value, enumeration, "", true);
        if !valid return false;

        defer free(text);

        if target {
            append(builder, "cast(");
            if !jai_model_type(builder, target, scope, 0, 0) return false;
            append(builder, ") (");
        }

        append(builder, text);
        if target append(builder, ")");
        if target && nominal && nominal.type_of_enum enum_printed.* = true;

        return !builder.failed;
    }

    // Infinity and NaN have no decimal spelling: they are written as the bits of the float, as Jai reads `0h7FC00000`.
    if literal.literal_kind == .FLOAT {
        bits := (cast(*u64) *literal.float_value).*;

        if (bits & 0x7ff0000000000000) == 0x7ff0000000000000 {
            single := base != null && base.size == 4;
            digits := ifx single then 8 else 16;
            value: u64 = bits;

            if single {
                narrow := cast(float32) literal.float_value;
                value = (cast(*u32) *narrow).*;
            }

            append(builder, "0h");

            for 0..digits - 1 {
                nibble := (value >> cast(u64) ((digits - 1 - it) * 4)) & 0xf;
                append(builder, ifx nibble < 10 then cast(u8) (#char "0" + nibble) else cast(u8) (#char "A" + nibble - 10));
            }

            return !builder.failed;
        }
    }

    if base && base.flags & .BOOL && numeric && (!nominal || !nominal.type_of_enum) {
        truth: bool;
        if literal.literal_kind == .INTEGER truth = literal.int_value != 0;
        if literal.literal_kind == .UNSIGNED_INTEGER truth = literal.uint_value != 0;
        if literal.literal_kind == .FLOAT truth = literal.float_value != 0;

        append(builder, ifx truth then "true" else "false");

        return true;
    }

    if numeric && binding_wide_integer_type(base) {
        if literal.literal_kind == .FLOAT return false;

        // Wide targets retain the represented 64-bit decimal payload. The
        // replacement limb type is not a scalar-cast construction contract.
        if hexadecimal {
            bits := literal.uint_value;
            if literal.literal_kind == .INTEGER bits = (cast(*u64) *literal.int_value).*;
            emit_integer_bits(builder, bits, integer_emission_bytes(base), (base.number_flags & .SIGNED) != 0, true);
        } else if literal.literal_kind == .INTEGER append_integer(builder, literal.int_value, false);
        else append_integer(builder, literal.uint_value, false);

        return !builder.failed;
    }

    // A constant of a record type can be another one's value.
    if target && literal.literal_kind == .IDENTIFIER && literal.identifier && base && base.type_of_struct && !base.pointer_to {
        source := strip_type(literal.identifier.type, typedefs = true, enums = true);
        if !source || source.pointer_to || source.type_of_struct != base.type_of_struct return false;

        return jai_named_type(builder, literal.identifier, scope, 0);
    }

    if target {
        if base && base.pointer_to {
            // A string literal for a `const char *`: the literal's zero-terminated bytes.
            if literal.literal_kind == .STRING && binding_char_pointer(base) {
                emit_model_quoted(builder, literal.string_value);
                append(builder, ".data");

                return !builder.failed;
            }

            if literal.literal_kind != .NULL return false;
        } else if base && (base.number_flags || binding_wide_integer_type(base)) {
            if !numeric && literal.literal_kind != .ENUM {
                if literal.literal_kind != .IDENTIFIER || !literal.identifier return false;
                source := strip_type(literal.identifier.type, typedefs = true, enums = true);
                if !source || (!source.number_flags && !(source.flags & .BOOL)) return false;
            }

            if literal.literal_kind == .FLOAT && !(base.number_flags & .FLOAT) return false;
        } else if base && base.hardcoded_jai_string == "string" {
            if literal.literal_kind != .STRING return false;
        } else return false;

        append(builder, "cast(");
        if !jai_model_type(builder, target, scope, 0, 0) return false;

        append(builder, ") (");
    } else if literal.literal_kind == .UNSIGNED_INTEGER append(builder, "cast(u64) (");

    if numeric && base && base.number_flags && !(base.number_flags & .FLOAT) {
        bits: u64;
        if literal.literal_kind == .INTEGER bits = (cast(*u64) *literal.int_value).*;
        else bits = literal.uint_value;
        emit_integer_bits(builder, bits, integer_emission_bytes(base), (base.number_flags & .SIGNED) != 0, hexadecimal);
    } else if literal.literal_kind == .NULL append(builder, "null");
    else if literal.literal_kind == .INTEGER append_integer(builder, literal.int_value, hexadecimal);
    else if literal.literal_kind == .UNSIGNED_INTEGER append_integer(builder, literal.uint_value, hexadecimal);
    else if literal.literal_kind == .FLOAT {
        append(builder, jai_float_text(literal.float_value));
    } else if literal.literal_kind == .STRING emit_model_quoted(builder, literal.string_value);
    else if literal.literal_kind == .IDENTIFIER {
        if !jai_named_type(builder, literal.identifier, scope, 0) return false;
        if !binding_template_arguments(builder, literal.template_instantiation_params, .[], scope, 0) return false;
    } else if literal.literal_kind == .ENUM {
        if !literal.enum_type || !literal.enum_value || !looks_like_valid_identifier(literal.enum_value.output_name) return false;
        if !jai_named_type(builder, cast(*Declaration) literal.enum_type, scope, 0) return false;
        print_to_builder(builder, ".%", literal.enum_value.output_name);
        enum_printed.* = true;
    } else return false;

    if target || literal.literal_kind == .UNSIGNED_INTEGER append(builder, ")");

    return !builder.failed;
}

jai_expression_fragment :: (builder: *String_Builder, expression: *Expression, scope: *Declaration, hexadecimal: bool, enum_printed: *bool, depth: int) -> bool {
    if !expression return false;
    if !BE_Traversal.enter(.EXPRESSION, expression) return false;

    defer BE_Traversal.leave();
    if expression.kind == .LITERAL return jai_literal_fragment(builder, cast(*Literal) expression, null, scope, hexadecimal, enum_printed);
    if expression.kind == .TYPE_REFERENCE return jai_model_type(builder, (cast(*Type_Reference) expression).type, scope, 0, depth + 1);
    if expression.kind == .STRUCT_LITERAL return jai_struct_literal_fragment(builder, cast(*Struct_Literal) expression, scope, hexadecimal, enum_printed, depth, false);

    if expression.kind == .PAREN_EXPRESSION {
        append(builder, "(");
        if !jai_operand_fragment(builder, (cast(*Paren_Expression) expression).child, scope, hexadecimal, enum_printed, depth + 1) return false;
        append(builder, ")");
        return true;
    }

    if expression.kind == .UNARY_OPERATOR {
        node := cast(*Unary_Operator) expression;
        if node.op == "sizeof" {
            if !node.child || node.child.kind != .TYPE_REFERENCE return false;
            append(builder, "size_of(");
        } else {
            if node.op != "+" && node.op != "-" && node.op != "~" && node.op != "!" return false;
            print_to_builder(builder, "%(", node.op);
        }

        if !jai_operand_fragment(builder, node.child, scope, hexadecimal, enum_printed, depth + 1) return false;

        append(builder, ")");

        return true;
    }

    if expression.kind == .BINARY_OPERATOR {
        node := cast(*Binary_Operator) expression;
        valid := false;

        for candidate: string.["+", "-", "*", "/", "%", "<<", ">>", "&", "|", "^", "&&", "||", "==", "!=", "<", ">", "<=", ">="] if node.op == candidate valid = true;
        if !valid return false;

        append(builder, "(");
        if !jai_operand_fragment(builder, node.lhs, scope, hexadecimal, enum_printed, depth + 1) return false;

        print_to_builder(builder, " % ", node.op);
        if !jai_operand_fragment(builder, node.rhs, scope, hexadecimal, enum_printed, depth + 1) return false;

        append(builder, ")");

        return true;
    }

    return false;
}

// Writes an operand. The expression is written only when untyped constants give its value (gm_arithmetic_is_exact), so an
// unsigned literal needs no type, which would become the expression's: `1u << 4` is a value for a `u32`.
jai_operand_fragment :: (builder: *String_Builder, operand: *Expression, scope: *Declaration, hexadecimal: bool, enum_printed: *bool, depth: int) -> bool {
    if operand && operand.kind == .LITERAL {
        literal := cast(*Literal) operand;

        if literal.literal_kind == .UNSIGNED_INTEGER && literal.uint_value <= 0x7fffffffffffffff {
            if hexadecimal print_to_builder(builder, "0x%", FormatInt.{ value = literal.uint_value, base = 16 });
            else print_to_builder(builder, "%", literal.uint_value);

            return !builder.failed;
        }
    }

    return jai_expression_fragment(builder, operand, scope, hexadecimal, enum_printed, depth);
}

// Whether `value` is written as a value of `target`. An unsigned literal has the C type it had, which can be another one, and
// an integer is no `bool` and no value of an enum.
binding_needs_its_type :: (value: *Expression, target: *CType) -> bool {
    if value.kind != .LITERAL return false;

    kind := (cast(*Literal) value).literal_kind;
    if kind == .UNSIGNED_INTEGER return true;
    if kind != .INTEGER return false;

    underlying := strip_type(target, typedefs = true);

    return underlying && (underlying.type_of_enum || underlying.flags & .BOOL);
}

// With the `record` the values initialize, or the type of the array's elements, an unsigned value is written as the type of
// its member or `element`.
jai_struct_literal_fragment :: (builder: *String_Builder, node: *Struct_Literal, scope: *Declaration, hexadecimal: bool, enum_printed: *bool, depth: int, omit_name: bool, record: *Struct = null, element: *CType = null) -> bool {
    if !node || node.values.count < 0 || (node.values.count > 0 && !node.values.data) return false;
    if !BE_Traversal.enter(.STRUCT_LITERAL, node) return false;

    defer BE_Traversal.leave();
    if node.member_names && node.member_names.count != node.values.count return false;
    if !omit_name && !node.is_array append(builder, node.type_name);

    append(builder, ifx node.is_array then ".[" else ".{");

    members: [..] *Declaration;

    defer array_free(members);

    if record {
        for member: record.declarations {
            if !member || member.kind != .DECLARATION || member.storage_class == .Static || member.bitfield_width > 0 || (member.decl_flags & .IS_METADATA) != 0 continue;
            array_add(*members, member);
        }
    }

    for value, index: node.values {
        if index > 0 append(builder, ", ");

        member := ifx index < members.count then members[index];

        if node.member_names {
            member = null;
            for members if it.name == node.member_names[index] member = it;
            print_to_builder(builder, "% = ", ifx member then member.output_name else node.member_names[index]);
        }

        unsigned := value.kind == .LITERAL && (cast(*Literal) value).literal_kind == .UNSIGNED_INTEGER;

        if element && (unsigned || value.kind == .STRUCT_LITERAL) {
            if !jai_target_expression_fragment(builder, value, element, scope, hexadecimal, enum_printed, depth + 1) return false;
            continue;
        }

        // An unsigned value is written with the C type it had, which is not the member's: write it as the member's.
        if member && unsigned {
            if !jai_target_expression_fragment(builder, value, member.type, scope, hexadecimal, enum_printed, depth + 1) return false;
        } else if member && value.kind == .STRUCT_LITERAL {
            // A record inside the record writes its own unsigned values as its members' types too.
            nested := strip_type(member.type, typedefs = true);
            inner := ifx nested && nested.type_of_struct && !nested.pointer_to && !nested.array_element_type && !(nested.flags & .REFERENCE) then nested.type_of_struct else null;

            if !jai_struct_literal_fragment(builder, cast(*Struct_Literal) value, scope, hexadecimal, enum_printed, depth + 1, false, inner) return false;
        } else if !jai_expression_fragment(builder, value, scope, hexadecimal, enum_printed, depth + 1) return false;
    }

    append(builder, ifx node.is_array then "]" else "}");

    return !builder.failed;
}
