// A comma after a return type in an argument or parameter list separates the list, unless the
// text up to the next comma or closing bracket reaches a `{`.
apply :: (cb: (int) -> int, x: int) -> int {
    return cb(x);
}

named :: (
    cb: (int) -> result: int #must,
    other: (string) -> ok: bool,
    x: int,
) {}

defaults :: (cb: (int) -> bool = null, x: int = 1) {}

c_call :: (cb: (*void) -> s32 #c_call,
    data: *void) {}

nested :: (
    make: (seed: int) -> (int) -> int,
    seed: int,
) {}

parenthesized :: (split: (string) -> (head: string, tail: string), text: string) {}

typed :: #type (a: (int) -> int, b: int) -> int;

Table :: struct {
    hash: (string) -> u32;
    compare: (a: string, b: string) -> int #c_call;
}

main :: () {
    register(#type (int) -> int, null);
    sort(
        items,
        (a: int, b: int) -> int {
            return a - b;
        },
        true,
    );
    table := Table.{
        hash = (s: string) -> u32 {
            return 0;
        },
        compare = null,
    };
    one := .{
        run = (x: int) -> bool, string {
            return true, "";
        },
        name = "a",
    };
    two := .{
        run = (x: int) -> ok: bool, message: string = "" {
            return true;
        },
        name = "a",
    };
    three := .{ run = (x: int) -> (bool, string) {
        return true, "";
    },
        name = "a" };
    map(values, x => x * 2, (a, b) => a + b);
    call(
        inline (x: int) -> int #expand {
            return x;
        },
        2,
    );
}
