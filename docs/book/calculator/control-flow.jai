#import "Basic";
#import "Math";
#import "String";

Operator :: enum {
    ADD;
    SUBTRACT;
    MULTIPLY;
    DIVIDE;
    POWER;
}

// How many parentheses are open, for indenting the trace.
depth: int;

main :: () {
    inputs := string.["# the basics", "2 + 3 * 4", "10 / 4", "", "6 x 7", "2 ^ 3 ^ 2", "2 *"];

    for inputs {
        if !it.count || it[0] == #char "#" continue;

        value, ok := evaluate(it);
        if ok print("% = %\n", it, value);
        else print("%: not an expression\n", it);
    }

    value, ok := evaluate("((8 - 2) / 3 + 1) ^ 2", trace = true);
    if ok print("= %\n", value);
}

evaluate :: (source: string, trace := false) -> value: float64, ok: bool #must {
    value, next, ok := read_sum(source, 0, trace);
    all_read := skip_spaces(source, next) == source.count;

    return value, ok && all_read;
}

Reader :: #type (source: string, pos: int, trace: bool) -> float64, int, bool;

// A sum is made of products, joined by `+` and `-`.
read_sum :: (source: string, pos: int, trace: bool) -> value: float64, next: int, ok: bool {
    return read_chain(source, pos, trace, .[.ADD, .SUBTRACT], read_product);
}

// A product is made of powers, joined by `*` and `/`.
read_product :: (source: string, pos: int, trace: bool) -> value: float64, next: int, ok: bool {
    return read_chain(source, pos, trace, .[.MULTIPLY, .DIVIDE], read_power);
}

// Reads operands with `read_operand` for as long as one of `operators` joins them.
read_chain :: (source: string, pos: int, trace: bool, operators: [] Operator, read_operand: Reader) -> value: float64, next: int, ok: bool {
    value, next, ok := read_operand(source, pos, trace);

    while ok {
        op, found, after := read_operator(source, next);
        if !found || !array_find(operators, op) break;

        right: float64;
        right, next, ok = read_operand(source, after, trace);
        if !ok break;

        value = apply(op, value, right);
        if trace show_step(source, pos, next, value);
    }

    return value, next, ok;
}

// A power groups from the right: `2 ^ 3 ^ 2` is `2 ^ 9`.
read_power :: (source: string, pos: int, trace: bool) -> value: float64, next: int, ok: bool {
    value, next, ok := read_value(source, pos, trace);
    if !ok return value, next, false;

    op, found, after := read_operator(source, next);
    if !found || op != .POWER return value, next, true;

    exponent: float64;
    exponent, next, ok = read_power(source, after, trace);
    if !ok return 0, next, false;

    value = apply(.POWER, value, exponent);
    if trace show_step(source, pos, next, value);

    return value, next, true;
}

// A value is a number, or a whole sum in parentheses.
read_value :: (source: string, pos: int, trace: bool) -> value: float64, next: int, ok: bool {
    start := skip_spaces(source, pos);
    if start == source.count return 0, start, false;

    if source[start] == #char "(" {
        depth += 1;
        defer depth -= 1;

        value, next, ok := read_sum(source, start + 1, trace);
        close := skip_spaces(source, next);

        if !ok || close == source.count || source[close] != #char ")" return 0, close, false;

        return value, close + 1, true;
    }

    value, next := read_number(source, start);

    return value, next, next > start;
}

// The number that starts at `pos`, and the position just after it.
read_number :: (source: string, pos: int) -> value: float64, next: int {
    value: float64;
    next := pos;

    while next < source.count && is_digit(source[next]) {
        value = value * 10 + (source[next] - #char "0");
        next += 1;
    }

    return value, next;
}

// The operator at `pos` or after some spaces, and the position just after it.
read_operator :: (source: string, pos: int) -> op: Operator, found: bool, next: int {
    at := skip_spaces(source, pos);
    if at == source.count return .ADD, false, at;

    if source[at] == {
        case #char "+"; return .ADD, true, at + 1;
        case #char "-"; return .SUBTRACT, true, at + 1;
        case #char "x"; #through;
        case #char "*"; return .MULTIPLY, true, at + 1;
        case #char "/"; return .DIVIDE, true, at + 1;
        case #char "^"; return .POWER, true, at + 1;
    }

    return .ADD, false, at;
}

skip_spaces :: (source: string, pos: int) -> int {
    next := pos;
    while next < source.count && source[next] == #char " " next += 1;
    return next;
}

apply :: (op: Operator, a: float64, b: float64) -> float64 {
    if #complete op == {
        case .ADD; return a + b;
        case .SUBTRACT; return a - b;
        case .MULTIPLY; return a * b;
        case .DIVIDE; return a / b;
        case .POWER; return pow(a, b);
    }

    return 0;
}

show_step :: (source: string, start: int, end: int, value: float64) {
    for 1..depth print("  ");
    print("  % = %\n", trim(slice(source, start, end - start)), value);
}
