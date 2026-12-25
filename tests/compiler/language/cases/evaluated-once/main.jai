// Every expression written once is evaluated once, in the order written.
// Ours: that jaic runs each written operand once.
#import "Basic";

calls: [..] string;
bytes: [4] u8 = .[1, 2, 3, 4];

base :: () -> *u8 {
    array_add(*calls, "base");
    return bytes.data;
}

offset :: () -> int {
    array_add(*calls, "offset");
    return 2;
}

integer_plus_pointer :: () {
    p := offset() + base();

    assert(p.* == 3);
    assert(calls.count == 2 && calls[0] == "offset" && calls[1] == "base");
    array_reset(*calls);
}

next_number :: () -> int {
    array_add(*calls, "next");
    return 10 * calls.count;
}

ifx_without_then :: () {
    compared := ifx next_number() >= 5 else 0;

    assert(compared == 10 && calls.count == 1);
    negated := ifx !(next_number() > 1000) else 7;

    assert(negated == 20 && calls.count == 2);
    argument := ifx positive(next_number()) else 0;

    assert(argument == 30 && calls.count == 3);
    array_reset(*calls);
}

positive :: (n: int) -> bool {
    return n > 0;
}

Pair :: struct {
    first: int;
    second: int;
}

pair: Pair;
slots: [3] int;

slot :: () -> int {
    array_add(*calls, "slot");
    return 1;
}

pointed :: () -> *Pair {
    array_add(*calls, "pointed");
    return *pair;
}

multiple_targets :: () {
    other: int;
    slots[slot()], other = 4, 5;

    assert(slots[1] == 4 && other == 5 && calls.count == 1);
    pointed().first, pair.second = 6, 7;

    assert(pair.first == 6 && pair.second == 7 && calls.count == 2);
    array_reset(*calls);
}

two :: () -> int, int {
    array_add(*calls, "two");
    return 1, 2;
}

ifx_on_two_values :: () {
    first := ifx two() > 0 else 5;

    assert(first == 1 && calls.count == 1);
    array_reset(*calls);
}

assign_callers :: () #expand {
    `a, `b = 1, 2;
}

backtick_targets :: () {
    a, b: int;

    assign_callers();

    assert(a == 1 && b == 2);
}

main :: () {
    backtick_targets();
    ifx_on_two_values();
    integer_plus_pointer();
    multiple_targets();
    ifx_without_then();
    print("ok\n");
}
