// Spec conformance: docs/spec/statements/for-loops.md
#import "Basic";

LAST :: 4;

Countdown :: struct {
    from: int;
}

// A custom expansion sees a `for <` loop through the flags and iterates backward on its own terms.
for_expansion :: (c: Countdown, body: Code, flags: For_Flags) #expand {
    if flags & .REVERSE {
        for i: 1..c.from {
            `it := i;
            `it_index := i - 1;
            #insert body;
        }
    } else {
        for < i: 1..c.from {
            `it := i;
            `it_index := c.from - i;
            #insert body;
        }
    }
}

bounds_calls := 0;

bound :: (n: int) -> int {
    bounds_calls += 1;
    return n;
}

// A bound without a type of its own takes the type of the other.
bound_types :: () {
    for cast(u16) 3..5 {
        #assert type_of(it) == u16;
    }

    for 3..cast(u16) 5 {
        #assert type_of(it) == u16;
    }
}

main :: () {
    bound_types();
    // Loop form: no parentheses, braces optional, and the body is a scope of its own.
    count := 0;
    for 1..3 count += 1;

    for 1..3 {
        count += 1;
    }

    assert(count == 6);

    {
        it_outer := 5;

        for 1..2 {
            inner := it;
            assert(inner == it);
        }

        assert(it_outer == 5);
    }

    // Ranges: both ends are included; bounds are expressions or constants; named counters.
    sum := 0;
    for i: 0..LAST sum += i;

    assert(sum == 10);

    first_ten := 0;
    for i: 0..LAST + 5 first_ten += 1;

    assert(first_ten == 10);

    // A range whose end is below its start runs zero times, and `for <` runs it backward.
    runs := 0;
    for 5..3 runs += 1; // jailint: allow(reversed_range) the empty range is what is tested

    assert(runs == 0);

    trail: [..] int;
    for < 1..4 array_add(*trail, it);

    assert(trail.count == 4 && trail[0] == 4 && trail[3] == 1);

    // The end is evaluated once, before the first pass.
    bounds_calls = 0;
    for 1..bound(3) {}

    assert(bounds_calls == 1);

    limit := 3;
    passes := 0;

    for 1..limit {
        limit = 100; // jailint: allow(modified_range_bound) the range keeping the end it started with is what is tested
        passes += 1;
    }

    assert(passes == 3);

    // A range ending at the largest value of its type terminates.
    high := 0;
    for i: cast(u8) 253..cast(u8) 255 high += 1;

    assert(high == 3);

    low := 0;
    for i: cast(s8) -128..cast(s8) -126 low += 1;

    assert(low == 3);

    // An inner loop's names hide an outer loop's; an outer iterator stays visible otherwise.
    shadow := 0;

    for outer: 1..2 {
        shadow += outer * 10;
        for 1..2 shadow += outer + it;
    }

    assert(shadow == 10 + (1 + 1) + (1 + 2) + 20 + (2 + 1) + (2 + 2));

    for 1..2 {
        for 1..2 assert(it_index < 2);
    }

    // Collections: `for item: collection`, with the index as the second name.
    values := int.[10, 20, 30];
    total := 0;

    for v: values total += v;

    assert(total == 60);

    with_index := 0;
    for v, i: values with_index += v * (i + 1);

    assert(with_index == 10 + 40 + 90);

    dynamic: [..] int;
    for 1..4 array_add(*dynamic, it);

    dyn_total := 0;
    for dynamic dyn_total += it;

    assert(dyn_total == 10);

    text := "abc";
    letters := 0;

    for text letters += it;

    assert(letters == 97 + 98 + 99);

    // Iterating by value binds a copy: changing `it` leaves the array alone.
    copied := int.[1, 2, 3];
    for copied it *= 10;

    assert(copied[0] == 1 && copied[2] == 3);

    for v, i: copied copied[i] = v * v;

    assert(copied[1] == 4 && copied[2] == 9);

    // Iterating by pointer: `*` binds a pointer to each element.
    for *e: copied e.* = e.* + 1;

    assert(copied[0] == 2 && copied[1] == 5 && copied[2] == 10);

    for *copied {
        it.* *= 2;
    }

    assert(copied[0] == 4 && copied[2] == 20);

    // Filtering: an `if` after the collection visits only matching elements.
    evens := 0;
    for v: values if v != 20 evens += v;

    assert(evens == 40);

    // Custom iterators: the expansion is chosen by type; `for <` reaches it through the flags.
    forward := 0;
    for Countdown.{ 3 } forward = forward * 10 + it;

    assert(forward == 321);

    backward := 0;
    for < Countdown.{ 3 } backward = backward * 10 + it;

    assert(backward == 123);

    // break and continue work through the expansion.
    partial := 0;

    for Countdown.{ 5 } {
        if it == 4 continue;
        if it == 2 break;
        partial += it;
    }

    assert(partial == 5 + 3);

    // `it` and `it_index` are the defaults; naming replaces them.
    named := 0;
    for item, position: Countdown.{ 3 } named += item * 10 + position;

    assert(named == 30 + 21 + 12);

    // A range loop's variable is its counter: the next pass continues from an assigned value.
    visited := 0;

    for i: 0..5 {
        visited = visited * 10 + i;
        i += 1;
    }

    assert(visited == 24);

    // A scalar element is a copy, and assigning the index moves the loop on.
    elements := int.[1, 2, 3, 4];
    seen := 0;

    for elements {
        seen = seen * 10 + it;
        it = 0;
        it_index += 1;
    }

    assert(seen == 13);
    assert(elements[0] == 1 && elements[2] == 3);
}
