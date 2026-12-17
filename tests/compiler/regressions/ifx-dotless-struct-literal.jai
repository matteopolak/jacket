// An `ifx` arm may be a struct literal without its `.`, `{1}` as well as `.{1}`, taking its type
// from the other arm or the target. Braces that hold statements (a `;`, or a statement that ends in its own block)
// stay a block. A field whose value is itself a literal without its dot (`{ inner = { x = 1 } }`) stays a
// struct literal.
#import "Basic";

Data :: struct {
    x: int;
}

Pair :: struct {
    a: int;
    b: int = 5;
}

Wrapper :: struct {
    inner: Pair;
}

pick :: (c: bool) -> Pair {
    return ifx c then {
        1, 2
    } else {
        b = 3
    };
}

add :: (n: *int, by: int) {
    n.* += by;
}

main :: () {
    c := false;
    d := ifx c then Data.{ 1 } else {
        2
    };

    assert(d.x == 2);

    e: Data = ifx !c then {
        7
    } else .{ 8 };

    assert(e.x == 7);
    assert(pick(true).a == 1 && pick(true).b == 2);
    assert(pick(false).a == 0 && pick(false).b == 3);

    n := 0;

    f := ifx c then Data.{ 1 } else {
        n += 1;
        Data.{ 4 };
    }

    assert(f.x == 4 && n == 1);

    ifx c {
        add(*n, 10);
    } else {
        ifx !c {
            add(*n, 100);
        } else {
            add(*n, 1000);
        }
    }

    assert(n == 101);

    w: Wrapper = {
        inner = {
            a = 6,
        }
    };

    assert(w.inner.a == 6 && w.inner.b == 5);
}
// Cites: [@corpus-commits-2026-12-04-3-remove-extra-dot-syntax-dbechrd-jai], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:11:25], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 2:13:37]
