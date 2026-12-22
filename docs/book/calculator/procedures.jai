#import "Basic";
#import "String";

main :: () {
    run("2 + 3 * 4", "10 / 4", "(1 + 2) * 3", "7 $ 2", "2 *");
    run("(8 - 2) / 3 + 1", trace = true);
}

run :: (sources: ..string, trace := false) {
    for sources {
        value, ok := evaluate(it, trace);
        if ok show(it, value);
        else show(it, "not an expression");
    }
}

show :: (source: string, value: float64) {
    print("% = %\n", source, value);
}

show :: (source: string, problem: string) {
    print("%: %\n", source, problem);
}

evaluate :: (source: string, trace := false) -> value: float64, ok: bool #must {
    value, next, ok := read_sum(source, 0, trace);
    all_read := skip_spaces(source, next) == source.count;

    return value, ok && all_read;
}

Reader :: #type (source: string, pos: int, trace: bool) -> float64, int, bool;

// A sum is made of products, joined by `+` and `-`.
read_sum :: (source: string, pos: int, trace: bool) -> value: float64, next: int, ok: bool {
    return read_chain(source, pos, trace, "+-", read_product);
}

// A product is made of values, joined by `*` and `/`.
read_product :: (source: string, pos: int, trace: bool) -> value: float64, next: int, ok: bool {
    return read_chain(source, pos, trace, "*/", read_value);
}

// Reads operands with `read_operand` for as long as one of `operators` joins them.
read_chain :: (source: string, pos: int, trace: bool, operators: string, read_operand: Reader) -> value: float64, next: int, ok: bool {
    value, next, ok := read_operand(source, pos, trace);

    while ok {
        at := skip_spaces(source, next);
        if at == source.count || !contains(operators, source[at]) break;

        right: float64;
        right, next, ok = read_operand(source, at + 1, trace);
        if !ok break;

        value = apply(source[at], value, right);
        if trace print("  % = %\n", trim(slice(source, pos, next - pos)), value);
    }

    return value, next, ok;
}

// A value is a number, or a whole sum in parentheses.
read_value :: (source: string, pos: int, trace: bool) -> value: float64, next: int, ok: bool {
    start := skip_spaces(source, pos);
    if start == source.count return 0, start, false;

    if source[start] == #char "(" {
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

skip_spaces :: (source: string, pos: int) -> int {
    next := pos;
    while next < source.count && source[next] == #char " " next += 1;
    return next;
}

apply :: (op: u8, a: float64, b: float64) -> float64 {
    if op == #char "+" return a + b;
    if op == #char "-" return a - b;
    if op == #char "*" return a * b;
    return a / b;
}
