# Basics

Over the next several chapters we're going to build a calculator, which starts here as something that can only add and subtract whole numbers, working on a line of text that's written into the program. Here is all of it:

```jai program=calculator/first-look.jai
#import "Basic";

SOURCE :: "40 + 8 - 6";

main :: () {
    total := 0;
    number := 0;
    sign := 1;

    for SOURCE {
        if is_digit(it) {
            number = number * 10 + (it - #char "0");
        } else if it == #char "+" || it == #char "-" {
            total += sign * number;
            sign = ifx it == #char "+" then 1 else -1;
            number = 0;
        }
    }

    total += sign * number; // the last number has no operator after it

    print("% = %\n", SOURCE, total);
}
```

The loop goes through the string one byte at a time, gluing neighbouring digits together into `number`. Reaching a `+` or a `-` means the number is finished, so it gets added into `total` with whichever sign preceded it, and the new operator is remembered for the number that comes next. Anything else is skipped, which works out fine for spaces and badly for `2 * 3`, since the `*` disappears and the answer comes out as 23. We'll deal with that in the next chapter.

## Variables

`total := 0;` declares a variable and takes its type from the value, in this case `int`, which is a 64-bit signed integer. The long form spells the type out, `total: int = 0;`, and either half can be left off. With only a value you get the inference above, and with only a type, `total: int;`, the variable starts at zero, because Jai initializes everything by default. Zero means `false` for a `bool`, an empty string for a `string` and `null` for a pointer.

There are times when clearing memory is wasted work, typically for a large buffer that's about to be overwritten anyway, and for those you can ask for no initialization by writing `---` as the value:

```jai
#import "Basic";

main :: () {
    low, high := 1, 10;
    total, last: int;
    total = low + high;
    last = total;

    digits: [64] u8 = ---;
    digits[0] = #char "7";

    print("% % % % %\n", low, high, total, last, digits[0]);
}
```

The example also shows that several names can be declared at once, with one value each or with a shared type. An assignment has no value, so `last = total = 11;` is an error: give each its own line. The 55 at the end of the output is the character code for `7`, since `#char "7"` is nothing more than a `u8` holding that number, and `[64] u8` is an array of 64 of them.

## Constants

Writing `::` in place of `:=` gives you a constant, whose value has to be known while the program is compiling. `SOURCE` is one, and so is `main`. Because the compiler knows a constant's value, it can appear in places where a variable can't, such as the length of an array, and there is no storage for anything to assign to later. Types are values too, so a line like `Digit :: u8;` is an ordinary constant declaration that gives a type another name.

```jai
#import "Basic";

Digit :: u8;
WIDTH :: 4;
LIMIT :: WIDTH * 25;

main :: () {
    seen: [WIDTH] Digit;
    print("% slots, limit %\n", seen.count, LIMIT);
}
```

## Numbers

The integer types are `s8`, `s16`, `s32` and `s64` for signed values and `u8` through `u64` for unsigned ones, with `s128` and `u128` for when 64 bits aren't enough. `int` is another name for `s64`. On the floating-point side there's `float32`, which can also be written `float`, and `float64`. One thing to keep in mind is that a variable inferred from a literal such as `ratio := 0.5;` is a `float32`, so when you want the extra precision you have to say `ratio: float64 = 0.5;`.

A value converts to a different type on its own only when nothing can be lost on the way. That is how `it - #char "0"`, which is a `u8`, can be added into the `int` called `number` without any ceremony. Going the other direction you have to ask, and that includes some conversions you might expect to be automatic, like an `int` into a `float64`, which can't represent every 64-bit integer exactly:

```jai compile_fail
#import "Basic";

main :: () {
    count := 3;
    average: float64 = count;
    print("%\n", average);
}
```

You ask with `cast(float64) count`. When the destination is obvious from the context, you can also write `xx count` and leave the compiler to work out which cast you mean.

In a debug build, casting to a smaller integer type is checked while the program runs, so a value that doesn't fit stops the program with an explanation instead of quietly keeping whichever bits happen to survive:

```jai should_fail
#import "Basic";

main :: () {
    total := 300;
    small := cast(u8) total;
    print("%\n", small);
}
```

Sometimes keeping the low bits is exactly what you're after, when hashing or writing a binary format for instance, and then you say so with `cast,trunc(u8) total`, which gives 44.

The 128-bit types work like the smaller ones, including with `print`:

```jai
#import "Basic";

main :: () {
    big: u128 = 1;
    for 1..100 big *= 2;

    print("2 to the 100th is %\n", big);
}
```

The shifts `<<` and `>>` and the bitwise `&`, `|` and `^` all bind equally, tighter than `*`, and apply from left to right. That differs from C, so put parentheses around each shift when packing values together:

```jai
#import "Basic";

main :: () {
    red: u32 = 1;
    green: u32 = 2;

    print("% %\n", red | (green << 8), red | green << 8); // the second is (red | green) << 8
    print("%\n", 1 + 2 << 3); // 1 + (2 << 3)
}
```

```text
513 768
17
```

`jacket lint` warns where the two readings differ.

## Branches and loops

An `if` needs no parentheses around its condition, and a body that is a single statement needs no braces, although you may put a `then` before it to make the boundary easier to see. When you want a value instead of a branch, there is `ifx`, which the calculator uses to pick the sign. (You can also write `ifx` with braced blocks as a statement, where it behaves like a plain `if`.)

The `for` in the calculator walks a string, and the same keyword works on arrays, naming each element `it` and its position `it_index`. It also counts through ranges such as `1..3`, which include both ends. There's also `while`, for loops whose end isn't known up front, and `break` and `continue` do what you'd expect in either.

```jai
#import "Basic";

main :: () {
    for "7 + 3" {
        if it == #char " " continue;
        kind := ifx is_digit(it) then "a digit" else "an operator";
        print("position % holds %\n", it_index, kind);
    }

    n := 1234;
    while n > 0 {
        print("% ", n % 10);
        n /= 10;
    }
    print("\n");
}
```

## Printing

`print` takes its arguments in the order the `%` signs appear, unless you number them, as `%2` then `%1`, to use them in some other order. A literal percent sign is written `\%`. Padding, number bases and the number of decimals are chosen on the argument side, by wrapping the value in one of `Basic`'s formatting procedures:

```jai
#import "Basic";

main :: () {
    print("%2 is the answer to %1\n", "6 * 7", 42);
    print("[%] [%]\n", formatInt(42, minimum_digits = 5), formatInt(255, base = 16));
    print("%, or % in full\n", formatFloat(2.0 / 3, trailing_width = 2), 2.0 / 3);
}
```

For the exact rules behind any of this, see the reference pages on [declarations](../spec/basics/declarations.md), [types](../spec/types/types.md), [operators](../spec/expressions/operators.md) and [control flow](../spec/statements/control-flow.md).
