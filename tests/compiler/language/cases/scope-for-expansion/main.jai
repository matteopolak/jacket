#import "Basic";

Ring :: struct {
    values: [4] int;
    start: int;
}

// The loop's names are bound into `iterators`; the body is inserted into `body_scope`.
for_expansion :: (ring: *Ring, body: Code, flags: For_Flags, iterators: Scope, body_scope: Scope) #expand {
    for step: 0..ring.values.count - 1 {
        it := ring.values[(ring.start + step) % ring.values.count];
        it_index := step;
        #scope_bind(iterators)(it, it_index);
        #insert,scope(body_scope)(remove = #assert false "a ring cannot remove") body;
    }
}

// The older form, with the loop's names declared in the caller.
Countdown :: struct {
    from: int;
}

for_expansion :: (c: Countdown, body: Code, flags: For_Flags) #expand {
    for < i: 1..c.from {
        `it := i;
        `it_index := c.from - i;
        #insert body;
    }
}

main :: () {
    ring := Ring.{ values = .[10, 20, 30, 40], start = 2 };

    for ring print("% % ", it_index, it);

    print("\n");

    for value, position: ring {
        if position == 3 break;
        print("[%]=% ", position, value);
    }

    print("\n");

    total := 0;

    for ring {
        if it == 10 continue;
        total += it;
    }

    print("total %\n", total);

    for Countdown.{ 3 } print("% ", it);

    print("\n");
}
