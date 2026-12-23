// Conformance for docs/spec/procedures/returns.md.
#import "Basic";

// Return types.
half_of :: (x: int) -> float {
    return x / 2.0;
}

Pair :: struct {
    items: [2] int;
    label: string;
}

make_pair :: () -> Pair {
    return .{ items = .[1, 2], label = "pair" };
}

make_array :: () -> [3] int {
    result: [3] int;
    result[0] = 7;
    result[2] = 9;
    return result;
}

// A return type given as a compile-time value.
type_for :: ($T: Type) -> T {
    value: T;
    return value;
}

// A return type marked with `$` is a compile-time value that the arguments decide.
same_as :: (x: $T) -> $T {
    return x;
}

// A struct returned by value is copied shallowly: a pointer member still points at the original.
Holder :: struct {
    target: *int;
    tag: int;
}

pass_holder :: (h: Holder) -> Holder {
    return h;
}

// A procedure whose result is a type can name a variable's type when run at compile time.
type_of_flag :: (flag: bool) -> Type {
    return ifx flag then int else float;
}

// Multiple return values: parenthesized or comma separated.
paren_pair :: () -> (int, int) {
    return 1, 2;
}

comma_pair :: () -> int, bool {
    return 3, true;
}

triple :: () -> s32, string, float64 {
    return 4, "four", 4.5;
}

one_two :: () -> int, bool {
    return 1, true;
}

take_one :: (a: int) -> int {
    return a * 10;
}

// A procedure type with several results is parenthesised when more parameters follow it.
call_pair :: (producer: () -> (int, bool), extra: int) -> int {
    value, flag := producer();
    return ifx flag then value + extra else extra;
}

relay :: () -> int, bool {
    a, b := one_two();
    return a, b;
}

// Named return values.
named :: (x: int) -> (doubled: int, flag: bool) {
    doubled = x * 2;
    flag = x > 0;
    return doubled, flag;
}

// Array literals and types may be default values of named return values.
shape_defaults :: () -> (list: [2] int = .[4, 5], kind: Type = int, count := 3) {
    return;
}

// Named values may be returned in parentheses, selecting the slots by name.
named_in_parentheses :: (x: int) -> (value: int, success: bool) {
    return (success = x > 0, value = x * 3);
}

bare :: (x: int) -> (sum: int, difference: int) {
    sum = x + 1;
    difference = x - 1;
    return;
}

defaults :: (x: int) -> (index: s32, second: s32 = 0, third: s32 = 5) {
    return xx x;
}

early :: (x: int) -> (value: int, ok: bool) {
    value = 7;
    if x < 0 return;
    ok = true;
    return;
}

Entity :: struct {
    id: int;
}

nothing_yet :: (give: bool) -> (found: *Entity) {
    if !give return;
    return null;
}

// A return value that is a pointer returns an l-value.
Counter :: struct {
    n: int;
}

counter_slot :: (c: *Counter) -> *int {
    return *c.n;
}

// Return statements.
no_value :: (x: *int) {
    if x.* > 5 return;
    x.* = 99;
}

assigned :: () -> int {
    x := 3;
    y := x + 1;
    return y;
}

// Returns in macros.
require_positive :: (x: int) #expand {
    if x <= 0 return,invoker false;
}

guarded :: (x: int) -> bool {
    require_positive(x);
    return true;
}

fail_with :: (message: string) #expand {
    return,invoker 0, message;
}

parse :: (text: string) -> int, string {
    if text == "" fail_with("empty");
    return text.count, "";
}

// A one-line macro whose whole body is the return.
give_up :: () #expand {
    return,invoker -1;
}

gives_up :: () -> int {
    give_up();
    return 1;
}

// #must: results that cannot be discarded.
platform_init :: (window: int) -> success: bool #must {
    return window > 0;
}

foo :: ($f: (u32) -> u32, a: u32) -> u32 {
    return f(f(a));
}

add3 :: (a: u32) -> u32 #must {
    return a + 3;
}

two_must :: () -> int, bool #must {
    return 8, true;
}

macro_must :: (x: int) -> int #must #expand {
    return x + 2;
}

ignore :: (code: Code) #expand {}

// A value without a name fills its position, beside named ones.
mixed :: () -> (int, b: int) {
    return 1, b = 2;
}

mixed_macro :: () -> (int, b: int) #expand {
    return 3, b = 4;
}

name_first :: () -> (int, b: int) {
    return b = 2, 1;
}

name_first_macro :: () -> (int, b: int) #expand {
    return b = 4, 3;
}

left_out :: () -> (int, b: int = 5) {
    return 6;
}

left_out_macro :: () -> (int, b: int = 5) #expand {
    return 6;
}

positional_macro :: () -> (int, int) #expand {
    return 7, 8;
}

// Unnamed and named aggregates, the unnamed one copied before the named one it reads is overwritten.
pairs :: () -> (Pair, b: Pair) {
    b = .{ items = .[1, 2], label = "first" };
    return b, b = .{ items = .[3, 4], label = "second" };
}

pairs_macro :: () -> (Pair, b: Pair) #expand {
    b = .{ items = .[1, 2], label = "first" };
    return b, b = .{ items = .[3, 4], label = "second" };
}

// A `defer` runs after the values are evaluated: it can change a named result, not the other.
deferred :: () -> (int, b: int) {
    n := 3;

    defer {
        n += 100;
        b += 10;
    }

    return n, b = n;
}

deferred_macro :: () -> (int, b: int) #expand {
    n := 3;

    defer {
        n += 100;
        b += 10;
    }

    return n, b = n;
}

with_must :: () -> (int #must, b: int) {
    return 1, b = 2;
}

check_mixed_returns :: () {
    a, b := mixed();
    c, d := mixed_macro();

    assert(a == 1 && b == 2 && c == 3 && d == 4);

    e, f := name_first();
    g, h := name_first_macro();

    assert(e == 1 && f == 2 && g == 3 && h == 4);

    i, j := left_out();
    k, l := left_out_macro();
    m, n := positional_macro();

    assert(i == 6 && j == 5 && k == 6 && l == 5 && m == 7 && n == 8);

    p, q := pairs();
    r, s := pairs_macro();

    assert(p.label == "first" && p.items[1] == 2 && q.label == "second" && q.items[1] == 4);
    assert(r.label == "first" && r.items[1] == 2 && s.label == "second" && s.items[1] == 4);

    t, u := deferred();
    v, w := deferred_macro();

    assert(t == 3 && u == 13 && v == 3 && w == 13);

    x, y := with_must();

    assert(x == 1 && y == 2);
}

main :: () {
    check_mixed_returns();
    #run check_mixed_returns();
    // Return types.
    assert(half_of(5) == 2.5, "a float return");
    p := make_pair();

    assert(p.items[1] == 2 && p.label == "pair", "a struct returned by value");
    arr := make_array();

    assert(arr[0] == 7 && arr[1] == 0 && arr[2] == 9, "an array of fixed length");
    v := half_of(3);

    #assert type_of(v) == float32;
    assert(type_for(string) == "" && type_for(int) == 0, "a return type given by a compile-time value");

    assert(same_as(5) == 5 && same_as("s") == "s", "a return type marked with a dollar sign");
    target := 7;
    original := Holder.{ target = *target, tag = 1 };
    copied := pass_holder(original);

    original.tag = 2;
    assert(copied.target == *target && copied.tag == 1, "a returned struct is a shallow copy");
    typed: #run type_of_flag(true) = 3;

    #assert type_of(typed) == int;

    // Multiple return values.
    a, b := paren_pair();
    c, d := comma_pair();
    e, f, g := triple();

    assert(a == 1 && b == 2 && c == 3 && d && e == 4 && f == "four" && g == 4.5, "each value to its own variable");
    #assert type_of(e) == s32 && type_of(f) == string && type_of(g) == float64;
    first, _ := one_two();
    only_first := take_one(first);
    just_one, second := relay();

    assert(call_pair(one_two, 4) == 5, "a parenthesised result list in a parameter type");

    assert(first == 1 && only_first == 10 && just_one == 1 && second, "ignoring values and relaying them");
    ignored := paren_pair();

    assert(ignored == 1, "a caller may use only the first value");

    // Named return values.
    list, kind, count := shape_defaults();

    assert(list[0] == 4 && list[1] == 5 && kind == int && count == 3, "array literals and types as defaults");
    dd, ff := named(4);

    assert(dd == 8 && ff, "named values");
    pv, ps := named_in_parentheses(4);

    assert(pv == 12 && ps, "named values returned in parentheses");
    s, df := bare(5);

    assert(s == 6 && df == 4, "a bare return with named values");
    i0, i1, i2 := defaults(2);

    assert(i0 == 2 && i1 == 0 && i2 == 5, "named values keep their defaults");
    only_index := defaults(3);

    assert(only_index == 3, "values with defaults may be omitted");
    value, ok := early(-1);

    assert(value == 7 && !ok, "an early bare return keeps assigned and starting values");
    assert(nothing_yet(false) == null, "an unassigned named value starts at zero");

    // Return statements.
    five := 3;

    no_value(*five);
    big := 10;

    no_value(*big);
    assert(five == 99 && big == 10, "a bare return ends the procedure");
    assert(assigned() == 4, "a single return value");
    counter: Counter;
    counter_slot(*counter).* = 12;
    assert(counter.n == 12, "returning a pointer gives an l-value");

    // Returns in macros.
    assert(guarded(3) && !guarded(-1), "return,invoker leaves the invoker");
    assert(gives_up() == -1, "a macro whose body is the return");
    n, message := parse("");

    assert(n == 0 && message == "empty", "return,invoker with several values");
    assert(parse("abc") == 3, "the invoker continues otherwise");

    // #must.
    assert(platform_init(1), "a used #must result");
    ok2 := platform_init(0);

    assert(!ok2, "a stored #must result");
    assert(foo(add3, 0) == 6, "a #must procedure as a compile-time argument");
    x, y := two_must();
    _ := platform_init(2);

    assert(x == 8 && y, "all values of a #must procedure");
    plus := macro_must(1) + ifx platform_init(1) then 1 else 0;

    assert(plus == 4, "a #must macro result in an expression");
    ignore(platform_init(1));
    assigned := 0;
    assigned = macro_must(assigned);
    assert(assigned == 2, "a #must result assigned to a variable, or passed in a macro argument");
    t := #ifx platform_init(1) then 1 else 2;

    assert(t == 1, "a #must call inside #ifx");

    print("ok\n");
}
