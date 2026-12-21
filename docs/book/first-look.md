# Basics

The calculator starts as one loop that adds and subtracts the numbers in a fixed string, such as `12 + 30 - 2`.

## Declarations

Every declaration has the shape `name: Type = value`. Leave out the type and the compiler takes it from the value; leave out the value and the variable starts at zero. The calculator needs a running total, the number being read, and the operator before it:

```jai
#import "Basic";

main :: () {
    total: int = 0;
    number := 12; // the type comes from the value: int
    op := #char "+"; // a character literal, a u8
    digits: [16] u8 = ---; // no initial value at all
    pending: bool; // no value: starts at false

    total += number;
    digits[0] = #char "1";
    print("total %, op %, first digit %, pending %\n", total, op, digits[0], pending);
}
```

A `u8` prints as a number, so `op` shows as 43, the code of `+`. Types go after the name. `:=` is the `: =` form with no type between the colon and the equals sign. `---` skips the zeroing, for a buffer that is about to be filled anyway; reading it before writing gives whatever was in memory.

At file level, the order of declarations does not matter. A procedure can call one declared further down, and there are no header files or forward declarations.

## Constants

A second colon makes a constant: `name :: value`. A constant is fixed when the program is compiled, so it can be an array size or a type, and it can decide which code is compiled at all. The input is a constant for now, and a `TRACE` constant turns on a line per character:

```jai
#import "Basic";

SOURCE :: "12 + 30";
TRACE :: true;
Digit :: u8; // a type is a value, so it can be a constant too

main :: () {
    seen: [SOURCE.count] Digit; // the size is known while compiling

    for SOURCE {
        seen[it_index] = it;
        #if TRACE print("character % has code %\n", it_index, it);
    }

    print("% characters\n", seen.count);
}
```

Set `TRACE :: false;` and the `print` is not compiled at all: `#if` drops the branch before it is type-checked, so the dropped branch may refer to procedures that do not exist. Procedures and structs are constants too, which is why they are declared with `::`.

A variable cannot do any of this. Make the source a variable and the array no longer has a size the compiler knows:

```jai compile_fail
#import "Basic";

main :: () {
    source := "12 + 30";
    seen: [source.count] u8;
    print("%\n", seen);
}
```

A constant can also be computed by running code while compiling, which the calculator uses in [Running code while compiling](compile-time.md) to check its own answers before the program exists.

## Numbers and conversions

Integers are `s8` to `s64` and `u8` to `u64`; `int` is `s64`. Floats are `float32` and `float64`; `float` is `float32`. jaic also has `s128`, `u128` and `float128` ([128-bit numbers](../spec/types/types.md)) and the half-precision `float16` ([half-precision floats](../spec/types/types.md)). `bool` is `true` or `false`.

Each character of the source is a `u8`, so `c - #char "0"` turns a digit into its value. Jai converts on its own only when nothing can be lost, such as `u8` to `int`. Anything else needs `cast`:

```jai compile_fail
#import "Basic";

main :: () {
    total := 300;
    small: u8 = total;
    print("%\n", small);
}
```

```jai
#import "Basic";

main :: () {
    c := #char "7";
    digit := c - #char "0"; // still a u8
    total: int = 40 + digit; // u8 to int loses nothing

    average := cast(float) total / 2;
    small: u8 = xx (total / 2); // xx casts to whatever type the place needs
    low_bits := cast,trunc(u8) (total * 10); // keep the low 8 bits instead of checking

    print("total %, average %, small %, low bits %\n", total, average, small, low_bits);
}
```

`xx` is a cast whose target comes from where the value goes, for when spelling the type out adds nothing. A narrowing `cast` or `xx` is checked at run time in a debug build, so `cast(u8) (total * 10)` stops the program instead of wrapping; `cast,trunc` asks for the low bits. The [casts reference](../spec/types/casts.md) has every rule.

`s128` and `u128` multiply and shift like the other integers, which is enough for a value such as 2 to the power of 100:

```jai
#import "Basic";

main :: () {
    big: u128 = 1;
    for 1..100 big *= 2;

    print("%\n", big);
    print("%\n", big >> 98);
    print("%\n", big << 27);

    wide: s128 = -3;
    print("%\n", wide * 4);
}
```

## Conditions and loops

Conditions need no parentheses. A number, pointer or string can stand for a `bool`: it is true when it is not zero or empty. A single statement can follow the condition directly, or after `then`. `if` has no value.

`for` walks a range, both ends included, or the elements of an array or string. The current value is `it` and the position is `it_index`; `for c: ...` names it `c` instead. The calculator reads its source one character at a time. A digit extends the current number; an operator applies the previous operator to the total and starts a new number:

```jai program=calculator/first-look.jai
main :: () {
    total := 0;
    number := 0;
    op := #char "+";

    for c: SOURCE {
        if c >= #char "0" && c <= #char "9" {
            number = number * 10 + (c - #char "0");
        } else if c == #char "+" || c == #char "-" {
            if op == #char "+" then total += number;
            else total -= number;
            op = c;
            number = 0;
        }
    }

    if op == #char "+" then total += number;
    else total -= number;

    print("% = %\n", SOURCE, total);
}
```

It prints the right answer for this source and little else. Reading characters and doing arithmetic share one loop, the operator code is written twice, and a character it does not know, such as `*`, is skipped silently.

`for <` walks backwards, `while` is the plain loop, and `break` and `continue` take the name of a loop to act on an outer one. `ifx` is the expression form of `if`:

```jai
#import "Basic";

main :: () {
    source := "7 + 35";

    for c: source {
        if c == #char " " continue;
        print("% is %\n", it_index, ifx c >= #char "0" && c <= #char "9" then "a digit" else "an operator");
    }

    for < source print("%", string.{ 1, *it });
    print("\n");

    // The first two numbers that add up to 12.
    numbers := int.[4, 7, 3, 5];
    for a: numbers {
        for b: numbers {
            if a + b == 12 {
                print("% + % = 12\n", a, b);
                break a;
            }
        }
    }

    // The digits of 1234, last first.
    n := 1234;
    while n > 0 {
        print("% ", n % 10);
        n /= 10;
    }
    print("\n");
}
```

`string.{ 1, *it }` makes a one-character string out of a byte and `int.[4, 7, 3, 5]` is an array literal, both of which [Arrays and strings](arrays-and-strings.md) explains. There is no `switch` keyword and no three-part `for`. The switch is a form of `if`, covered in [Switches, loops and `defer`](control-flow.md).

`ifx` also works as a statement, with blocks that end in statements instead of values. It then does what `if` does. An assignment is an expression too, and its value is the value assigned, so `last = total = 30` sets both:

```jai
#import "Basic";

main :: () {
    digits := 0;
    others := 0;

    for c: "7 + 35" {
        if c == #char " " continue;

        ifx c >= #char "0" && c <= #char "9" {
            digits += 1;
        } else {
            others += 1;
        }
    }

    print("% digits, % other\n", digits, others);

    total, last: int;
    last = total = digits * 10;
    print("% %\n", total, last);
}
```

## Printing

`print` takes a format string where each `%` is the next argument, of any type: numbers, strings, structs, arrays, enums and types all print without a format letter. `%1`, `%2` pick arguments by position. For padding and bases, wrap the value in a `format*` helper:

```jai
#import "Basic";

main :: () {
    print("% = %\n", "6 * 7", 42);
    print("%2 is the answer to %1\n", "6 * 7", 42);
    print("[%] [%]\n", formatInt(42, minimum_digits = 5), formatInt(42, base = 16));
}
```

`print` writes to standard output. `sprint` returns the text as a new string and `tprint` returns it in temporary memory; [The context and allocators](memory.md) explains the difference.

The reference pages have the exact rules: [declarations and constants](../spec/basics/declarations.md), [numbers](../spec/types/types.md), [operators](../spec/expressions/operators.md) and [control flow](../spec/statements/control-flow.md).
