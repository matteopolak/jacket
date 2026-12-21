// Spec conformance: docs/spec/statements/for-expansion.md
#import "Basic";
#import "Hash_Table";

// Definition: a `for` over a struct looks up `for_expansion`, a macro that receives the value,
// the body and the flags and inserts the body with `#insert`. A pointer parameter is found for
// a value operand.
Bag :: struct {
    items: [3] int = .[1, 2, 3];
}

for_expansion :: (bag: *Bag, body: Code, flags: For_Flags) #expand {
    for i: 0..bag.items.count - 1 {
        `it := bag.items[i];
        `it_index := i;
        #insert body;
    }
}

// A by-value expansion for a different type; overload resolution picks by the iterated type.
Countdown :: struct {
    from: int;
}

for_expansion :: (c: Countdown, body: Code, flags: For_Flags) #expand {
    n := c.from;

    while n > 0 {
        `it := n;
        `it_index := c.from - n;
        #insert body;
        n -= 1;
    }
}

// A named expansion is chosen with `for :name` and need not be called `for_expansion`.
walk :: (bag: *Bag, body: Code, flags: For_Flags) #expand {
    for < i: 0..bag.items.count - 1 {
        `it := bag.items[i] * 10;
        `it_index := i;
        #insert body;
    }
}

// Signature with the two Scope parameters: the loop's names are bound into `iterators` and the
// body is inserted into `body_scope`.
Ring :: struct {
    values: [4] int;
    start: int;
}

for_expansion :: (ring: *Ring, body: Code, flags: For_Flags, iterators: Scope, body_scope: Scope) #expand {
    for step: 0..ring.values.count - 1 {
        it := ring.values[(ring.start + step) % ring.values.count];
        it_index := step;
        #scope_bind(iterators)(it, it_index);
        #insert,scope(body_scope)(remove = #assert false "a ring cannot remove") body;
    }
}

// Loop controls: named arguments to `#insert` replace break, continue and remove.
Grid :: struct {
    rows: [3][3] int;
    removed: int;
}

for_expansion :: (g: *Grid, body: Code, flags: For_Flags) #expand {
    `it_index := 0;

    for row, r: g.rows {
        for cell, c: row {
            `it := cell;
            #insert (break = break row, remove = {
                g.removed += 1;
            }) body;
            it_index += 1;
        }
    }
}

// A `continue` replacement runs in place of the loop's `continue`.
Skipper :: struct {
    values: [3] int = .[4, 5, 6];
    skipped: int;
}

for_expansion :: (s: *Skipper, body: Code, flags: For_Flags) #expand {
    for i: 0..s.values.count - 1 {
        `it := s.values[i];
        #insert (continue = {
            s.skipped += 1;
        }) body;
    }
}

main :: () {
    // Definition and loop syntax.
    b: Bag;
    sum := 0;

    for b sum += it * 10 + it_index;

    assert(sum == 63);

    seen := 0;

    for Countdown.{ 3 } seen = seen * 10 + it;

    assert(seen == 321);

    walked: [..] int;

    for: walk v, i: b {
        array_add(*walked, v);
        array_add(*walked, i);
    }

    assert(walked.count == 6);
    assert(walked[0] == 30 && walked[1] == 2 && walked[4] == 10 && walked[5] == 0);

    // The expansion is inlined: the body shares the loop's surrounding scope, and break and
    // continue act on the expansion's loop.
    stop_at := 0;

    for b {
        if it == 2 continue;
        if it == 3 break;
        stop_at = it;
    }

    assert(stop_at == 1);

    // Named iteration variables.
    firsts := 0;

    for value, position: b firsts += value * 100 + position;

    assert(firsts == 100 + 201 + 302);

    // The Scope-parameter signature.
    ring := Ring.{ values = .[10, 20, 30, 40], start = 2 };
    order: [..] int;

    for ring array_add(*order, it);

    assert(order.count == 4 && order[0] == 30 && order[1] == 40 && order[2] == 10 && order[3] == 20);

    for value, position: ring {
        if position == 3 break;
        assert(value == order[position]);
    }

    total := 0;

    for ring {
        if it == 10 continue;
        total += it;
    }

    assert(total == 90);

    // Replacement loop controls.
    g: Grid;

    for r: 0..2 for c : 0..2 g.rows[r][c] = r * 3 + c;

    visited := 0;

    for g {
        if it == 4 break;
        if it % 2 == 1 remove it;
        visited += 1;
    }

    assert(visited == 4 && g.removed == 2);

    // A continue replacement stands in for `continue` inside the body.
    skipper: Skipper;
    kept := 0;

    for skipper {
        if it == 5 continue;
        kept += it;
    }

    assert(skipper.skipped == 1 && kept == 15);

    // A for expansion also handles a hash table: `for table` and a named iterator.
    table: Table(string, int);

    table_set(*table, "a", 1);
    table_set(*table, "b", 2);
    table_total := 0;

    for table table_total += it;

    for value, key: table {
        assert(key.count == 1);
        table_total += value;
    }

    assert(table_total == 6);

    // Nested loops: each expansion's `it` and `it_index` belong to its own loop.
    nested := 0;

    for outer: Countdown.{ 2 } {
        for inner: Countdown.{ 2 } nested += outer * 10 + inner;
    }

    assert(nested == 22 + 21 + 12 + 11);
}
