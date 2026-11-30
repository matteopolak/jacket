# Control flow

A program that runs every line once, top to bottom, cannot do much. This chapter covers the ways a Jai program decides what to run and how often: `if`, loops, the `if ==` switch, and `defer`, which runs code when a block ends.

## if and else

`if` runs a block when a condition is true. The condition needs no parentheses, and it must be a `bool` or something that can stand for one: a number is true when it is not zero, a pointer or string when it is not empty.

```jai
#import "Basic";

main :: () {
    hour := 15;

    if hour < 12 {
        print("Good morning\n");
    } else if hour < 18 {
        print("Good afternoon\n");
    } else {
        print("Good evening\n");
    }
}
```

When the body is a single statement, the braces can go, and `then` separates the condition from it where that reads better: `if hour < 12 then print("morning\n");`.

`if` is a statement and has no value. For a value that depends on a condition, use `ifx`:

```jai
#import "Basic";

main :: () {
    count := 1;
    noun := ifx count == 1 then "apple" else "apples";
    print("% %\n", count, noun);
}
```

## Counting with for

`for` over a range runs its body once for each number, both ends included. Inside the body, `it` is the current value.

```jai
#import "Basic";

main :: () {
    for 1..5 {
        print("% squared is %\n", it, it * it);
    }
}
```

Naming the value replaces `it` with the name, which helps when loops are nested:

```jai
#import "Basic";

main :: () {
    for row: 1..3 {
        for column: 1..3 {
            print("% ", row * column);
        }

        print("\n");
    }
}
```

`for < 5..1` counts down. The same `for` walks the elements of an array, which [Arrays and strings](arrays-and-strings.md) shows; `it_index` then holds the position.

Here is the classic first loop, using everything so far. Before running it, predict what it prints for 15:

```jai
#import "Basic";

main :: () {
    for 1..15 {
        if it % 15 == 0 print("FizzBuzz\n");
        else if it % 3 == 0 print("Fizz\n");
        else if it % 5 == 0 print("Buzz\n");
        else print("%\n", it);
    }
}
```

The order of the tests matters: 15 is also divisible by 3, so the `% 15` test has to come first.

## while, break and continue

`while` repeats as long as its condition holds, for loops that do not know their count in advance. This one follows the Collatz rule until it reaches 1:

```jai
#import "Basic";

main :: () {
    n := 27;
    steps := 0;

    while n != 1 {
        if n % 2 == 0 n /= 2;
        else n = 3 * n + 1;
        steps += 1;
    }

    print("27 reaches 1 after % steps\n", steps);
}
```

`break` leaves the innermost loop and `continue` skips to its next round. Both take the name of a loop's value to act on an outer loop instead:

```jai
#import "Basic";

main :: () {
    // The first pair of numbers below 20 whose product is 91.
    for a: 1..19 {
        for b: a..19 {
            if a * b == 91 {
                print("% x % = 91\n", a, b);
                break a;
            }
        }
    }
}
```

## if == as a switch

Comparing one value against many is common enough to have its own form. `if value == { ... }` lists the cases, each starting with `case` and ending at the next one. A `case;` with no value is the default.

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

Cases do not fall into the next one unless they end with `#through`, so a forgotten `break` cannot run the wrong case. The `if ==` form works on integers, enums, strings and types. With an enum, the compiler can also check that every value has a case; [Structs, enums and unions](structs-and-enums.md) shows how.

## defer

`defer` schedules a statement to run when the enclosing block ends, however it ends: falling off the end, `return`, or `break`.

```jai
#import "Basic";

main :: () {
    print("open the file\n");
    defer print("close the file\n");

    for 1..3 {
        defer print("  end of round %\n", it);
        print("  round %\n", it);
    }

    print("done with the file\n");
}
```

Several `defer`s in one block run in reverse order, last first. Keeping the cleanup next to the setup means a new `return` added later cannot skip it, which matters most for memory. [Memory and allocators](memory.md) uses `defer free(...)` in almost every example.

The [control flow reference](../language/control-flow.md) has the rest: `for` over custom data, `remove` while looping, and labeled loops.
