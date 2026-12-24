// An `Any` made from a variable points at the variable, also when a later argument is a call.
#import "Basic";

Pair :: struct {
    first: int;
    name: string;
}

set :: (any: Any, n: int) {
    if any.type.type == {
        case .INTEGER; (cast(*int) any.value_pointer).* = n;
        case .STRING; (cast(*string) any.value_pointer).* = "written";
        case .STRUCT; (cast(*Pair) any.value_pointer).first = n;
        case;
    }
}

set_all :: (n: int, targets: ..Any) {
    for targets set(it, n);
}

set_all_first :: (targets: ..Any, n: int = 0) {
    for targets set(it, n);
}

set_macro :: (any: Any, n: int) #expand {
    set(any, n);
}

four :: () -> int {
    return 4;
}

// A plain parameter takes the value from before the calls to its right.
seen :: (a: int, b: string, p: Pair, bumped: int) {
    text := tprint("% % % %", a, b, p.first, bumped);

    assert(text == "101 changed 100 201", text);
}

bump :: (a: *int, b: *string, p: *Pair) -> int {
    a.* += 100;
    b.* = "changed";
    p.first += 100;
    return a.*;
}

global: int;

main :: () {
    local: int;
    text := "before";
    pair: Pair;
    array: [3] int;
    pointer := *array[2];

    set(local, four());
    assert(local == 4);
    set(text, four());
    assert(text == "written");
    set(pair, four());
    assert(pair.first == 4);
    set(pair.name, four());
    assert(pair.name == "written");
    set(array[1], four());
    assert(array[1] == 4);
    set(pointer.*, four());
    assert(array[2] == 4);
    set(global, four());
    assert(global == 4);

    a, b, c, d: int;

    set(n = four(), any = a);
    set_all(four(), b, c);
    set_all_first(d, n = four());
    assert(a == 4 && b == 4 && c == 4 && d == 4);

    e, f, g: int;

    set_all_first(e, f, n = four());
    set_macro(g, four());
    assert(e == 4 && f == 4 && g == 4);

    procedure := set;
    h: int;

    procedure(h, four());
    assert(h == 4);

    // The value shown through an `Any` is the variable's when it is read.
    x := 1;
    s := "old";
    p: Pair;

    shown := tprint("% % % %", x, s, p.first, bump(*x, *s, *p));

    assert(shown == "101 changed 100 101", shown);

    seen(x, s, p, bump(*x, *s, *p));
    print("ok\n");
}

// test.stdout: "ok\n"
// Ours: an `Any` of a variable is that variable
