// Whether the operators of a C expression give the same value in Jai, where a constant has no width until it is used:
// `-1U / 2` is 2147483647 in C and `-1 / 2` is 0. The compiler gives the value of each part, so what C's types do on the
// way shows as a value that the written operator does not give.

#scope_module

// What a part of the expression is once it is written in Jai.
Exact_Part :: struct {
    exact := true;
    integer := false;
    value: s64;
    beyond := false; // The value is above the largest `s64`.
    size := 0; // The bytes of the type the written part has; 0 for a constant without one.
    signed := true;
    sign_bit := false; // A 1 was shifted into the sign, as in `1 << 31`: Jai's constant is positive, with the same bits.
    written_as_integer := false; // The text is an integer's, though the value may be a float.
}

// Whether `cursor` means in Jai what it means in C. `casts_kept` is whether the casts are written too.
gm_arithmetic_is_exact :: (cursor: CXCursor, casts_kept: bool) -> bool {
    return gm_exact_part(cursor, casts_kept).exact;
}

#scope_file

gm_exact_part :: (cursor: CXCursor, casts_kept: bool) -> Exact_Part {
    result := gm_evaluated_part(cursor);
    if cursor.kind == .UnaryExpr || cursor.kind == .CallExpr || cursor.kind == .StmtExpr || cursor.kind == .InitListExpr return result;

    children := native_children(cursor);

    defer array_free(children);
    parts: [..] Exact_Part;

    defer array_free(parts);

    for child: children if clang_isExpression(child.kind) != 0 {
        part := gm_exact_part(child, casts_kept);
        if !part.exact return .{ exact = false };
        array_add(*parts, part);
    }

    if cursor.kind == {
        case .ParenExpr;
            if parts.count == 1 return parts[0];

        case .UnexposedExpr;
            if parts.count == 1 {
                // `bool on = 1 / 3` is an integer in Jai.
                truth := clang_getCanonicalType(clang_getCursorType(cursor)).kind == .Bool;
                if truth && parts[0].written_as_integer && !casts_kept result.exact = false;

                gm_exact_conversion(*result, parts[0]);
            }

        case .CStyleCastExpr;
            if parts.count == 1 && !casts_kept gm_exact_conversion(*result, parts[0]);
            else if result.integer gm_part_has_type(*result, cursor);

        case .UnaryOperator;
            if parts.count == 1 gm_exact_unary(*result, clang_getCursorUnaryOperatorKind(cursor), parts[0]);

        case .BinaryOperator;
            if parts.count == 2 gm_exact_binary(*result, clang_getCursorBinaryOperatorKind(cursor), parts[0], parts[1]);

        case;
    }

    return result;
}

// The value the compiler gives the part. A value with the top bit of its unsigned type is written with that type.
gm_evaluated_part :: (cursor: CXCursor) -> Exact_Part {
    type := clang_getCanonicalType(clang_getCursorType(cursor));
    result: Exact_Part;
    integer := (type.kind >= .Char_U && type.kind <= .ULongLong) || (type.kind >= .Char_S && type.kind <= .LongLong) || type.kind == .Enum;

    if !integer return result;

    result.written_as_integer = true;
    evaluated := clang_Cursor_Evaluate(cursor);

    defer if evaluated clang_EvalResult_dispose(evaluated);
    if !evaluated || clang_EvalResult_getKind(evaluated) != .Int return result;

    result.integer = true;

    if clang_EvalResult_isUnsignedInt(evaluated) {
        result.signed = false;
        value := clang_EvalResult_getAsUnsigned(evaluated);

        result.value = (cast(*s64) *value).*;
        result.beyond = result.value < 0;

        bits := cast(u64) (clang_Type_getSizeOf(type) * 8);
        if bits >= 8 && bits <= 64 && (value >> (bits - 1)) & 1 gm_part_has_type(*result, cursor);
    } else result.value = clang_EvalResult_getAsLongLong(evaluated);

    return result;
}

gm_part_has_type :: (part: *Exact_Part, cursor: CXCursor) {
    type := clang_getCanonicalType(clang_getCursorType(cursor));
    if type.kind != .Enum part.size = clang_Type_getSizeOf(type);
}

// A conversion that is not written has to keep the value; the written part keeps its own type.
gm_exact_conversion :: (result: *Exact_Part, from: Exact_Part) {
    if result.integer && from.integer && (result.value != from.value || result.beyond != from.beyond) result.exact = false;
    if result.integer && !from.written_as_integer result.exact = false;

    if from.size {
        result.size = from.size;
        result.signed = from.signed;
    }

    result.written_as_integer = from.written_as_integer;
    result.sign_bit = from.sign_bit;
}

gm_exact_unary :: (result: *Exact_Part, kind: CXUnaryOperatorKind, operand: Exact_Part) {
    result.written_as_integer = operand.written_as_integer;
    if !result.integer || !operand.integer return;

    if operand.sign_bit {
        result.exact = false;
        return;
    }

    if kind == .Minus result.exact = !operand.beyond && !result.beyond && result.value == -operand.value;
    else if kind == .Not result.exact = gm_exact_complement(result.*, operand);
    else return;

    gm_operator_has_type(result, operand);
}

// An operand with an unsigned type has the bits of that type only; one without a type is an `s64`.
gm_exact_complement :: (result: Exact_Part, operand: Exact_Part) -> bool {
    if operand.size == 0 || operand.signed return !operand.beyond && !result.beyond && result.value == ~operand.value;
    if operand.size >= 8 return result.value == ~operand.value;

    return result.value == (~operand.value & ((1 << (operand.size * 8)) - 1));
}

gm_exact_binary :: (result: *Exact_Part, kind: CXBinaryOperatorKind, left: Exact_Part, right: Exact_Part) {
    result.written_as_integer = left.written_as_integer && right.written_as_integer;

    // `(float) 1 / 3` without its cast divides integers.
    if kind == .Div && result.written_as_integer && !result.integer result.exact = false;
    if !result.integer || !left.integer || !right.integer return;

    a, b, value := left.value, right.value, result.value;

    // These give a `u64` the same value in both languages.
    whole := (left.beyond && !left.signed && left.size == 8) || (right.beyond && !right.signed && right.size == 8 && kind != .Shr);
    unwrapped := kind == .Shr || kind == .Div || kind == .Rem || kind == .And || kind == .Or || kind == .Xor || (kind >= .Cmp && kind <= .NE);

    if whole && unwrapped && (left.beyond || a >= 0) && (right.beyond || b >= 0) {
        if kind < .Cmp || kind > .NE {
            result.size = 8;
            result.signed = false;
        }

        return;
    }

    if left.beyond || right.beyond || result.beyond {
        result.exact = false;
        return;
    }

    // The mask of a flag, `1 << 31`, is written as it is: C's `int` and Jai's constant have the same bits.
    bitwise := kind == .Or || kind == .Xor || kind == .And;

    result.sign_bit = (kind == .Shl && a > 0 && value < 0 && gm_same_low_bits(value, a, b)) || (bitwise && (left.sign_bit || right.sign_bit));

    if (left.sign_bit || right.sign_bit) && !bitwise {
        result.exact = false;
        return;
    }

    if !result.sign_bit if kind == {
        case .Add; result.exact = value == a + b;
        case .Sub; result.exact = value == a - b;
        case .Mul; result.exact = value == a * b && (a == 0 || value / a == b);
        case .Shl; result.exact = b >= 0 && b < 64 && value == a << b && value >> b == a;
        case;
    }

    if !result.exact return;

    shift := kind == .Shl || kind == .Shr;
    typed := ifx shift || left.size >= right.size then left else right;

    if !shift {
        // An `s32` and a `u32` have no common type.
        if left.size && right.size && left.signed != right.signed result.exact = false;
        if !gm_fits_part_type(left.value, typed) || !gm_fits_part_type(right.value, typed) result.exact = false;
    }

    gm_operator_has_type(result, typed);

    if kind >= .Cmp && kind <= .NE {
        result.size = 0;
    }
}

// The result of an operator has the type of `operand`, which has to hold it.
gm_operator_has_type :: (result: *Exact_Part, operand: Exact_Part) {
    if !operand.size return;

    fits := ifx result.beyond then operand.size == 8 && !operand.signed else gm_fits_part_type(result.value, operand);
    if !fits result.exact = false;

    result.size = operand.size;
    result.signed = operand.signed;
}

// Whether `a << b` in an `int` is `value`, whose sign it set.
gm_same_low_bits :: (value: s64, a: s64, b: s64) -> bool {
    return b >= 0 && b < 32 && a <= 0x7fffffff && cast,no_check(s32) (a << b) == value;
}

gm_fits_part_type :: (value: s64, part: Exact_Part) -> bool {
    if part.size == 0 return true;
    if !part.signed && value < 0 return false;
    if part.size >= 8 return true;

    bits := part.size * 8;
    if part.signed return value >= -(1 << (bits - 1)) && value < 1 << (bits - 1);

    return value < 1 << bits;
}
