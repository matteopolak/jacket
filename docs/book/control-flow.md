# Switches, loops and defer

Jai has no `switch` keyword. Comparing one value against many is a form of `if`, with cases that never fall through by accident and an optional check that every enum value is handled. Loops add removal while iterating and pointer iteration, and `defer` replaces destructors and `goto cleanup`.

## if == as a switch

`if value == { ... }` lists cases. Each `case` takes a constant and runs until the next `case`; a bare `case;` is the default:

```jai
#import "Basic";

describe :: (n: int) -> string {
    if n == {
        case 0; return "zero";
        case 1; return "one";
        case 2; #through;
        case 3; return "a few";
        case; return "many";
    }
}

main :: () {
    for 0..4 print("%: %\n", it, describe(it));
}
```

A case runs only its own statements. To continue into the next case's statements, end a case with `#through`, which is how `2` and `3` share one body above. A forgotten `break` cannot run the wrong case, because there is nothing to forget.

The switch works on integers, enums, strings and types. A procedure that takes a `Type` can branch on it:

```jai
#import "Basic";

name_of :: (T: Type) -> string {
    if T == {
        case int; return "a whole number";
        case string; return "some text";
        case; return "something else";
    }
}

main :: () {
    command := "stop";

    if command == {
        case "go"; print("going\n");
        case "stop"; print("stopping\n");
    }

    print("%, %, %\n", name_of(int), name_of(string), name_of(float));
}
```

Case values must be constants and may not repeat. Switching on a struct or an array is an error.

## #complete

Marking a switch on an enum `#complete` makes the compiler check that every value has a case. A default `case;` does not count, so adding a value to the enum later points at every switch that needs updating:

```jai compile_fail
#import "Basic";

Direction :: enum {
    NORTH;
    EAST;
    SOUTH;
    WEST;
}

arrow :: (d: Direction) -> string {
    if #complete d == {
        case .NORTH; return "^";
        case .EAST; return ">";
        case .SOUTH; return "v";
    }

    return "?";
}

main :: () {
    print("%\n", arrow(.WEST));
}
```

Add `case .WEST; return "<";` and it compiles. A value outside the enum's members can still reach the switch at run time, through a cast; a `#complete` switch with no default then stops the program with a message instead of running no case.

## More than counting

Over an array, `for` gives each element as `it` and its index as `it_index`. Naming both, `for value, index: array`, replaces the two names. Two prefixes change the walk: `for *` gives a pointer to each element, so the body can change the array, and `for <` walks backwards.

Inside a `for` over a resizable array, `remove it;` deletes the current element. It moves the last element into the hole, which keeps removal cheap but does not keep the order, and the moved element is visited next:

```jai
#import "Basic";

main :: () {
    prices := float.[1.5, 2.25, 10];
    for *prices it.* *= 2; // it is a pointer to the element
    print("doubled: %\n", prices);

    for value, index: prices print("%: % ", index, value);
    print("\n");

    numbers: [..] int;
    defer array_free(numbers);
    for 1..6 array_add(*numbers, it);

    for numbers if it % 2 == 0 remove it;
    print("odd numbers: %\n", numbers);
}
```

`while name := condition` binds the condition's value to `name` and names the loop, so `break name` can leave it from inside a nested loop. Ranges can be written as `for 0..count - 1` for zero-based counts; both ends are always included. A `for` over your own data structure goes through a macro you write, covered in [Macros and custom iteration](macros.md).

## defer

`defer` schedules a statement for the end of the enclosing block, however the block ends: falling off the end, `return`, `break` or `continue`. Several `defer`s run in reverse order, last first:

```jai
#import "Basic";

process :: (name: string, fail: bool) -> bool {
    print("open %\n", name);
    defer print("close %\n", name);

    buffer := NewArray(64, u8);
    defer array_free(buffer);

    if fail {
        print("  % failed, returning early\n", name);
        return false;
    }

    print("  work on %\n", name);
    return true;
}

main :: () {
    process("a.txt", fail = false);
    process("b.txt", fail = true);

    for 1..2 {
        defer print("  end of round %\n", it);
        print("round %\n", it);
    }
}
```

The early `return` in `process` still closes the file and frees the buffer. Cleanup sits next to the setup it undoes, so a `return` added later cannot skip it. A `defer` only runs if it was reached: one written after an early `return` does not run on that return.

`defer` works on blocks, not on objects. Nothing runs when a struct goes out of scope or is copied, which keeps copies cheap and makes every cleanup visible in the code.

The [control flow reference](../language/control-flow.md) lists every loop and case rule.
