// Every shape of return list the comparison in ../native/formatter_headers.rs must agree on. The
// file only has to parse; nothing type checks it.

statement_level :: () -> int, string {}
named :: () -> result: int = 3, ok := true #must, text: string = "" {}
parenthesized :: () -> (int, bool) {}
semicolons :: () -> (a: int; b: bool) {}
must :: () -> int #must, bool #must {}
nothing :: () -> () {}
greedy_inner :: () -> (cb: (int) -> bool, n: int) {}
greedy_nested :: () -> (int) -> int, bool;
nested_parens :: () -> ((int) -> bool, string) {}
element_types :: () -> [..] *[4] $T, [] u8, [] ((int) -> int) {}
arrays: () -> [] (int) -> int, bool;
polymorphic :: () -> $T/interface Shape, $U/Other, Table(string, int).Entry {}

aggregates :: () -> struct {
    x: int;
    y: int;
}, union {
    a: int;
}, enum u8 {
    A;
}, int {}

distinct_type :: () -> #type,distinct u32, type_of(context.allocator) {}
foreign :: (x: int) -> int #foreign libc "abs";
elsewhere :: () -> int, bool #elsewhere kernel32;
builtin :: () -> int #compiler "name";
flags :: () -> int #c_call #no_context {}
defaulted_call :: () -> a: int = size_of(int) * 2, b := cast(u8) 3, c: Vector3 = .{ 1, 2, 3 } {}
defaulted_lambda :: () -> f := x => x, g: [] int = .[1, 2], h := Color.RED | .BLUE {}
deprecated :: () -> int #deprecated "old";

program :: () -> int #modify {
    return true;
} {}

typed :: #type (a: (int) -> int, b: int) -> int, bool;
bare: (*Vector3) -> int, bool;

Members :: struct {
    a: (string) -> u32, bool;
    b: (a: string, b: (int) -> int, c: int) -> int #c_call;
    c: #type (int) -> int = null;
}

lists :: () {
    apply :: (cb: (int) -> int, x: int) -> int {}
    both :: (
        cb: (int) -> result: int #must,
        other: (string) -> ok: bool,
        x: int,
    ) {}
    defaults :: (cb: (int) -> bool = null, x: int = 1) {}

    run((x: int) -> bool, string {
        return true, "";
    }, 1);
    run((x: int) -> a: int, b: bool {
        return 1, true;
    }, c);
    run((x: int) -> (bool, string) {
        return true, "";
    }, "a");
    run(#type (int) -> int, null);
    run(#type (cb: (int) -> int, n: int) -> void, x);
    run(inline (x: int) -> int #expand {
        return x;
    });
    run(#run -> int, bool {
        return 1, true;
    }, 2);
    run((x: int) -> int, string #c_call {
        return 1, "";
    });
    run((x: int) -> int, y);
    run((x: int) -> int, .{ 1, 2 });
    run((x: int) -> int, .[1, 2], { 3 });
    values := .{ run = (x: int) -> bool, string {
        return true, "";
    }, name = "a" };
    array := (#type () -> int).[a, b];
    grouped: ((int) -> int, bool);
}
