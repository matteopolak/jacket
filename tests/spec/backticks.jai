// Checks the rules of docs/spec/macros/backticks.md.
#import "Basic";

// Name resolution in macros: a backticked name is looked up in the scope the macro was expanded in.
add_to_total :: (amount: int) #expand {
    `total += amount;
}

// A name without a backtick is local to the macro, and a backticked name of the same spelling is the caller's.
shadowing :: () #expand {
    count := 100;
    `count += 1;
    assert(count == 100);
}

// A backticked declaration defines the variable in the caller's scope.
declare_negation :: (value: int) #expand {
    `negation := -value;
}

// A backticked declaration and a backticked defer: the variable lives on the caller's stack.
Log :: struct {
    entries: [..] int;
}

open_log :: () #expand {
    `log: Log;
    `defer array_free(`log.entries);
}

// A backtick before `return` returns from the caller.
return_if_negative :: (value: int) #expand {
    if value < 0 `return -1;
}

early :: (value: int) -> int {
    return_if_negative(value);
    return value;
}

// A backtick on `push_context` applies the push to the caller's context.
Marker :: struct {
    value: int;
}

#add_context marker: Marker;

mark_caller :: (value: int) #expand {
    new_context := context;
    new_context.marker.value = value;
    `push_context,defer_pop new_context;
}

// Loops: a for_expansion declares `it` and `it_index` in the caller's loop body.
Countdown :: struct {
    from: int;
}

for_expansion :: (countdown: Countdown, body: Code, flags: For_Flags) #expand {
    for i: 0..countdown.from - 1 {
        `it := countdown.from - i;
        `it_index := i;
        #insert body;
    }
}

main :: () {
    // Name resolution: a backticked name refers to the caller's variable.
    total := 5;

    add_to_total(3);
    add_to_total(4);
    assert(total == 12);

    count := 1;

    shadowing();
    assert(count == 2);

    // Declarations in macros: the declared variable is visible after the expansion.
    declare_negation(9);
    assert(negation == -9);

    // Declarations and defer in macros: the variable lives in the caller's frame and the deferred code runs at its end.
    {
        open_log();
        array_add(*log.entries, 4);
        assert(log.entries.count == 1 && log.entries[0] == 4);
    }

    // A backtick on `return` leaves the caller.
    assert(early(-5) == -1 && early(5) == 5);

    // A backticked push_context applies to the caller's context for the rest of the caller's block.
    {
        mark_caller(7);
        assert(context.marker.value == 7);
    }

    assert(context.marker.value == 0);

    // A backtick in a for expansion makes `it` and `it_index` visible to the loop body.
    seen := 0;
    last_index := -1;

    for Countdown.{ 4 } {
        seen += it;
        last_index = it_index;
    }

    assert(seen == 10 && last_index == 3);
}
