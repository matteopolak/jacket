# Jai for C and Rust programmers

This chapter covers the parts of Jai that have a direct counterpart in C, C++, Rust or Zig: declarations, numbers, conditions, loops and printing. It moves fast. The chapters after it are about what Jai does differently.

## Declarations

Every declaration has the shape `name: Type = value`. Leave out the type and the compiler takes it from the value; leave out the value and the variable starts at zero.

```jai
#import "Basic";

main :: () {
    lives: int = 3;
    speed := 2.5; // the type comes from the value: float
    score: int; // no value: starts at 0
    pixels: [4] u8 = ---; // no initial value at all

    score += 100;
    pixels[0] = 255;
    print("lives %, speed %, score %, first pixel %\n", lives, speed, score, pixels[0]);
}
```

Types go after the name, as in Rust and Zig. `:=` is the `: =` form with no type between the colon and the equals sign. `---` skips the zeroing, for a buffer that is about to be filled anyway; reading it before writing gives whatever was in memory.

At file level, the order of declarations does not matter. A procedure can call one declared further down, and there are no header files or forward declarations.

## Constants

A second colon makes a constant: `name :: value`. A constant is fixed when the program is compiled, and that is what makes it more than a variable that cannot change. It can size an array, name a type, and decide which code is compiled at all:

```jai
#import "Basic";

GRID :: 3;
Cell :: u8; // a type is a value, so it can be a constant too
DEBUG_DRAW :: false;

main :: () {
    board: [GRID][GRID] Cell;
    for 0..GRID - 1 board[it][it] = 1;

    #if DEBUG_DRAW {
        // Not compiled at all while DEBUG_DRAW is false.
        draw_debug_overlay(board);
    }

    print("% bytes: %\n", size_of(type_of(board)), board);
}
```

`draw_debug_overlay` is declared nowhere, and the program still builds: `#if` drops the branch before it is type-checked. Set `DEBUG_DRAW :: true;` and the compiler reports the missing procedure. Procedures and structs are constants too, which is why they are declared with `::`.

A variable cannot do any of this. Make the size a variable and the array no longer has a size the compiler knows:

```jai compile_fail
#import "Basic";

main :: () {
    grid := 3;
    board: [grid][grid] u8;
    print("%\n", board);
}
```

A constant can also be computed by running code while compiling (`FIB :: #run fibonacci(50);`), the subject of [Running code while compiling](compile-time.md).

## Numbers and conversions

Integers are `s8` to `s64` and `u8` to `u64`; `int` is `s64`. Floats are `float32` and `float64`; `float` is `float32`. A character literal is `#char "A"`, a `u8`. `bool` is `true` or `false`.

Jai converts on its own only when nothing can be lost: `u8` to `int`, `int` to `float64`. Anything else needs `cast`:

```jai compile_fail
#import "Basic";

main :: () {
    price := 9.99;
    cents: int = price * 100;
    print("%\n", cents);
}
```

```jai
#import "Basic";

main :: () {
    price := 9.99;
    cents := cast(int) (price * 100);

    big := 300;
    small: u8 = xx (big / 2); // xx casts to whatever type the place needs
    low_bits := cast,trunc(u8) big; // keep the low 8 bits instead of checking

    print("% cents, small %, low bits %\n", cents, small, low_bits);
}
```

`xx` is a cast whose target comes from where the value goes, for when spelling the type out adds nothing. A narrowing `cast` or `xx` is checked at run time in a debug build, so `cast(u8) big` stops the program instead of wrapping; `cast,trunc` asks for the low bits. The [casts reference](../language/casts-and-conversions.md) has every rule.

## Conditions and loops

Conditions need no parentheses. A number, pointer or string can stand for a `bool`: it is true when it is not zero or empty. A single statement can follow the condition directly, or after `then`. `if` has no value; `ifx` is the expression form, like C's `?:`.

`for` walks a range, both ends included, or the elements of an array. The current value is `it`, the position `it_index`, and naming the value replaces `it`. `for <` walks backwards. `while` is the plain loop. `break` and `continue` take the name of a loop to act on an outer one:

```jai
#import "Basic";

main :: () {
    for 1..3 {
        print("% %\n", it, ifx it == 1 then "apple" else "apples");
    }

    primes := int.[2, 3, 5, 7];
    for primes print("primes[%] = %\n", it_index, it);
    for < p: primes print("% ", p);
    print("\n");

    // The first pair below 20 whose product is 91.
    for a: 1..19 {
        for b: a..19 {
            if a * b == 91 {
                print("% x % = 91\n", a, b);
                break a;
            }
        }
    }

    n := 27;
    steps := 0;
    while n != 1 {
        if n % 2 == 0 then n /= 2;
        else n = 3 * n + 1;
        steps += 1;
    }
    print("27 reaches 1 in % steps\n", steps);
}
```

There is no `switch` keyword and no C-style three-part `for`. The switch is a form of `if`, covered with the rest of the loop features in [Switches, loops and defer](control-flow.md).

## Printing

`print` takes a format string where each `%` is the next argument, of any type: numbers, strings, structs, arrays, enums and types all print without a format letter. `%1`, `%2` pick arguments by position. For padding and bases, wrap the value in a `format*` helper.

```jai
#import "Basic";

Point :: struct {
    x, y: int;
}

main :: () {
    print("% % % %\n", 42, "text", Point.{ 3, 4 }, float);
    print("%2 before %1\n", "first", "second");
    print("[%] [%]\n", formatInt(42, minimum_digits = 5), formatInt(255, base = 16));
}
```

`print` writes to standard output. `sprint` returns the text as a new string and `tprint` returns it in temporary memory; [The context and allocators](memory.md) explains the difference.

## What Jai leaves out

- **Classes and methods.** Structs are plain data, and procedures take them as parameters. `using` and `#as` give composition and a form of subtyping ([Structs, enums and unions](structs-and-enums.md)).
- **Closures.** A procedure inside another one cannot see the outer one's locals. Macros can ([Macros and custom iteration](macros.md)).
- **Exceptions.** A procedure returns several values, typically a result and whether it worked ([Procedures and multiple results](procedures.md)).
- **Destructors.** Cleanup is written next to setup with `defer` ([Switches, loops and defer](control-flow.md)).
- **Generics as a separate language.** Polymorphic procedures and compile-time code are ordinary Jai ([Polymorphism](polymorphism.md), [Running code while compiling](compile-time.md)).
- **A garbage collector.** Memory is explicit, and the implicit `context` chooses where it comes from ([The context and allocators](memory.md)).

The reference pages have the exact rules: [declarations and constants](../language/declarations-and-constants.md), [numbers](../language/numbers.md), [operators](../language/operators.md) and [control flow](../language/control-flow.md).
