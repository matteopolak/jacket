// A macro can return another macro, which is applied during compilation.
// Page: docs/spec/macros/macros.md, "Return".
// Cites: [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 1:02:25]
#import "Basic";

pick :: () -> ((int) -> int) #expand {
    doubled :: (v: int) -> int #expand {
        return v * 2;
    }

    return doubled;
}

tripled :: (v: int) -> int #expand {
    return v * 3;
}

// A constant `#if` chooses which macro is returned, and one declared at file scope does as well.
choose :: ($large: bool) -> ((int) -> int) #expand {
    halved :: (v: int) -> int #expand {
        return v / 2;
    }

    #if large {
        return tripled;
    } else {
        return halved;
    }
}

// The returned macro reads a constant of the expansion that declared it.
adder :: ($amount: int) -> ((int) -> int) #expand {
    add :: (v: int) -> int #expand {
        return v + amount;
    }

    return add;
}

main :: () {
    value := pick()(4);

    assert(value == 8);
    assert(choose(true)(10) == 30 && choose(false)(10) == 5);
    assert(adder(1)(10) == 11 && adder(5)(10) == 15);
}
