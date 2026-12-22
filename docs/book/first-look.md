# Basics

The first version of the calculator is small: a single loop over a fixed string such as `12 + 30 - 2`, adding and subtracting as it goes.

## Declarations

A full declaration has a name, a type and a value: `name: Type = value`. You rarely need all three. Without a type, the variable takes the type of the value, and without a value, it starts at zero. The calculator needs a running total, the number it is in the middle of reading, and the operator that came before that number:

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

The type goes after the name, and `:=` is only `: =` with the type left out. `op` prints as 43 because a `u8` is a number, and 43 is the code of `+`. `---` turns the zeroing off. Use it for a buffer you are about to fill anyway, because reading it first gives you whatever happened to be in that memory.

At file level, order doesn't matter. A procedure can call one that is declared further down, so there are no header files or forward declarations.

## Constants

With a second colon in place of the equals sign, `name :: value`, you get a constant. Its value is fixed when the program is compiled, so the compiler can use it: as the size of an array, as a type, or to decide which code gets compiled at all. For now the calculator's input is a constant, and another one, `TRACE`, turns on a line of output for each character:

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

Try setting `TRACE :: false;`. The `print` is then not merely skipped but never compiled. `#if` drops the branch before type checking, so the dropped code could even call procedures that don't exist. Procedures and structs are constants as well, which is why they too are declared with `::`.

A variable can't do any of this. If the source is a variable, the compiler doesn't know how big to make the array:

```jai compile_fail
#import "Basic";

main :: () {
    source := "12 + 30";
    seen: [source.count] u8;
    print("%\n", seen);
}
```

A constant can also be computed by running code during compilation. In [Running code while compiling](compile-time.md), the calculator does that to check its own answers before the program even exists.

## Numbers and conversions

Signed integers are `s8` to `s64`, unsigned ones `u8` to `u64`, and plain `int` means `s64`. Floats come as `float32` and `float64`, and `float` means `float32`. jaic also has `s128`, `u128` and `float128` ([128-bit numbers](../spec/types/types.md)) and the half-precision `float16` ([half-precision floats](../spec/types/types.md)). A `bool` is `true` or `false`.

A character of the source is a `u8`, so `c - #char "0"` turns a digit into its value. Jai converts on its own only when nothing can be lost, such as from `u8` to `int`. For anything else you have to write `cast`:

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

`xx` is a cast that gets its target type from wherever the value is going, for places where spelling the type out would add nothing. In a debug build, a narrowing `cast` or `xx` is checked while the program runs, so `cast(u8) (total * 10)` would stop it here: 470 doesn't fit in a `u8`. When the low bits are what you want, say so with `cast,trunc`. The [casts reference](../spec/types/casts.md) has every rule.

The 128-bit integers multiply and shift like the smaller ones, so a value such as 2 to the power of 100 is no trouble:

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

Conditions go without parentheses, and they don't have to be a `bool`. A number, pointer or string works too, and counts as true when it isn't zero or empty. If the body is a single statement, it can follow the condition directly or after `then`. An `if` has no value.

`for` goes over a range, including both ends, or over the elements of an array or string. Inside the loop, `it` is the current value and `it_index` is its position. Writing `for c: ...` names the value `c` instead.

That is enough to write the calculator. It reads the source a character at a time. A digit extends the number being read. An operator means the number is complete, so the loop applies the previous operator to the total and starts on a new number:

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

The answer is right, but the program is fragile. Reading characters and doing arithmetic are tangled in one loop, the code that applies an operator appears twice, and a character it doesn't know, such as `*`, is silently skipped.

`for <` goes backwards, and `while` is there for loops that aren't over a range or a collection. `break` and `continue` act on the innermost loop, unless you give them the name of an outer one. And `ifx` is the version of `if` that does have a value:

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

`string.{ 1, *it }` makes a one-character string out of a byte, and `int.[4, 7, 3, 5]` is an array literal. [Arrays and strings](arrays-and-strings.md) explains both. Jai has no three-part `for` and no `switch` keyword. A switch is written as a form of `if`, covered in [Switches, loops and `defer`](control-flow.md).

`ifx` can also be used as a statement, with blocks that end in statements instead of values, and then it does what `if` does. Assignments, for their part, are expressions whose value is whatever was assigned, so `last = total = 30` sets both variables:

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

Each `%` in a `print` string takes an argument of any type. Numbers, strings, structs, arrays, enums and even types all print without a format letter. Write `%1` or `%2` to pick an argument by its position. To pad a number or change its base, wrap it in one of the `format*` helpers:

```jai
#import "Basic";

main :: () {
    print("% = %\n", "6 * 7", 42);
    print("%2 is the answer to %1\n", "6 * 7", 42);
    print("[%] [%]\n", formatInt(42, minimum_digits = 5), formatInt(42, base = 16));
}
```

`print` writes to standard output. When you want the text as a string instead, `sprint` returns a new one and `tprint` returns one in temporary memory. [The context and allocators](memory.md) explains the difference.

The exact rules are in the reference pages: [declarations and constants](../spec/basics/declarations.md), [numbers](../spec/types/types.md), [operators](../spec/expressions/operators.md) and [control flow](../spec/statements/control-flow.md).
