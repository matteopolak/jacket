#import "Basic";

main :: () {
    run("12 + 30 - 2", "6 * 7", "1 + 2 * 3", "4 $ 4", "2 +");
    run("8 / 2 / 2", trace = true);
}

run :: (sources: ..string, trace := false) {
    for sources {
        result, ok := evaluate(it, trace);
        if ok show(it, result);
        else show(it, "not an expression");
    }
}

show :: (source: string, result: int) {
    print("% = %\n", source, result);
}

show :: (source: string, error: string) {
    print("%: %\n", source, error);
}

evaluate :: (source: string, trace := false) -> result: int, ok: bool #must {
    kind, value, pos := next_token(source, 0);
    if kind != #char "0" return 0, false;

    total := value;

    while true {
        kind, _, pos = next_token(source, pos);
        if kind == 0 break;

        apply, is_operator := operator_for(kind);
        if !is_operator return 0, false;

        kind, value, pos = next_token(source, pos);
        if kind != #char "0" return 0, false;

        total = apply(total, value);
        if trace print("  % -> %\n", value, total);
    }

    return total, true;
}

// The kind of the token at `pos` (the operator's character, `0` for a number,
// 0 at the end), its value, and where the next token starts.
next_token :: (source: string, pos: int) -> kind: u8, value: int, next: int {
    i := pos;
    while i < source.count && source[i] == #char " " i += 1;
    if i == source.count return 0, 0, i;

    if !is_digit(source[i]) return source[i], 0, i + 1;

    value := 0;

    while i < source.count && is_digit(source[i]) {
        value = value * 10 + (source[i] - #char "0");
        i += 1;
    }

    return #char "0", value, i;
}

Operator :: #type (int, int) -> int;

operator_for :: (c: u8) -> apply: Operator, ok: bool {
    if c == #char "+" return (a, b) => a + b, true;
    if c == #char "-" return (a, b) => a - b, true;
    if c == #char "*" return (a, b) => a * b, true;
    if c == #char "/" return (a, b) => a / b, true;

    return null, false;
}
