#import "Basic";

Token_Kind :: enum {
    END;
    NUMBER;
    OPERATOR;
    UNKNOWN;
}

Operator :: enum {
    ADD;
    SUBTRACT;
    MULTIPLY;
    DIVIDE;
    POWER;
}

main :: () {
    inputs: [..] string;

    defer array_free(inputs);

    array_add(*inputs, "12 + 30 - 2", "", "6 x 7", "2 ^ 10", "", "1 + 2 * 3", "4 $ 4");
    for inputs if it == "" remove it;

    for inputs {
        result, ok := evaluate(it, trace = it_index < 2);
        if ok print("% = %\n", it, result);
        else print("%: not an expression\n", it);
    }
}

evaluate :: (source: string, trace := false) -> result: int, ok: bool {
    if trace print("> %\n", source);

    defer if trace print("< %\n", source);

    kind, total, _, pos := next_token(source, 0);
    if kind != .NUMBER return 0, false;

    while true {
        op_kind, _, op, after_op := next_token(source, pos);
        if op_kind == .END break;
        if op_kind != .OPERATOR return 0, false;

        number_kind, value, _, after_number := next_token(source, after_op);
        if number_kind != .NUMBER return 0, false;

        total = apply(op, total, value);
        if trace print("  % % -> %\n", op, value, total);

        pos = after_number;
    }

    return total, true;
}

next_token :: (source: string, pos: int) -> kind: Token_Kind, value: int, op: Operator, next: int {
    i := pos;
    while i < source.count && source[i] == #char " " i += 1;
    if i == source.count return .END, 0, .ADD, i;

    c := source[i];
    if c == {
        case #char "+"; return .OPERATOR, 0, .ADD, i + 1;
        case #char "-"; return .OPERATOR, 0, .SUBTRACT, i + 1;
        case #char "x"; #through;
        case #char "*"; return .OPERATOR, 0, .MULTIPLY, i + 1;
        case #char "/"; return .OPERATOR, 0, .DIVIDE, i + 1;
        case #char "^"; return .OPERATOR, 0, .POWER, i + 1;
    }

    if !is_digit(c) return .UNKNOWN, 0, .ADD, i + 1;

    value := 0;

    while i < source.count && is_digit(source[i]) {
        value = value * 10 + (source[i] - #char "0");
        i += 1;
    }

    return .NUMBER, value, .ADD, i;
}

apply :: (op: Operator, a: int, b: int) -> int {
    if #complete op == {
        case .ADD; return a + b;
        case .SUBTRACT; return a - b;
        case .MULTIPLY; return a * b;
        case .DIVIDE; return a / b;
        case .POWER;
            result := 1;
            for 1..b result *= a;

            return result;
    }

    return 0;
}
