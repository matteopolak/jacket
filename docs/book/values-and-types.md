# Values and types

Every value in a Jai program has a type the compiler knows before the program runs. This chapter covers how to name values, the types numbers and text come in, and how to turn one type into another.

## Variables

A variable is declared with `name: type = value`. Either half can be left out. Leave out the type and the compiler takes it from the value; leave out the value and the variable starts at zero.

```jai
#import "Basic";

main :: () {
    lives: int = 3;
    speed := 2.5; // the type comes from the value: float
    score: int; // no value: starts at 0

    score += 100;
    lives -= 1;
    print("lives %, speed %, score %\n", lives, speed, score);
}
```

`:=` is the same as `: =` with nothing between the colon and the equals sign. You will write it far more often than the long form.

Starting at zero is a choice the language makes for you, and it is almost always the one you want. When a large buffer is about to be filled anyway, `---` asks for no initial value at all: `pixels: [4096] u8 = ---;`. Reading such a variable before writing it gives whatever was in memory.

## Constants

`::` declares a constant. Its value is fixed when the program is compiled, so it can size an array or pick a branch at compile time, and it can never be assigned to.

```jai
#import "Basic";

SECONDS_PER_DAY :: 24 * 60 * 60;

main :: () {
    days :: 7;
    print("% seconds in a week\n", days * SECONDS_PER_DAY);
}
```

Try adding `days = 8;` inside `main` and running it. The compiler refuses, because `days` is a constant.

A constant number has no fixed size until it is used. `SECONDS_PER_DAY` above becomes an `int` where an `int` is needed and a `float` where a `float` is needed, so one constant serves both.

## Numbers

Integers come in signed (`s8`, `s16`, `s32`, `s64`) and unsigned (`u8`, `u16`, `u32`, `u64`) sizes. `int` is `s64`. Floating-point numbers are `float32` and `float64`; `float` is `float32`.

```jai
#import "Basic";

main :: () {
    small: u8 = 200;
    big: s64 = 9_000_000_000;
    ratio: float64 = 1.0 / 3.0;
    hex := 0xff;

    print("% % % %\n", small, big, ratio, hex);
    print("an int is % bytes, a u8 is %\n", size_of(int), size_of(u8));
}
```

Underscores in a number are for reading and mean nothing to the compiler.

Integer division drops the remainder, and `%` gives it:

```jai
#import "Basic";

main :: () {
    print("17 / 5 = %, remainder %\n", 17 / 5, 17 % 5);
    print("17.0 / 5 = %\n", 17.0 / 5);
}
```

A value that does not fit its type is a compile error when the compiler can see it:

```jai compile_fail
#import "Basic";

main :: () {
    level: u8 = 300;
    print("%\n", level);
}
```

`u8` holds 0 to 255. When the value is only known while the program runs, a debug build checks the arithmetic instead, and the release profile leaves the check out for speed ([build profiles](build-profiles.md)).

## Booleans and characters

`bool` is `true` or `false`. Comparisons make one, and `&&`, `||` and `!` combine them.

```jai
#import "Basic";

main :: () {
    temperature := 21;
    comfortable := temperature >= 18 && temperature <= 24;

    print("comfortable: %\n", comfortable);

    letter := #char "A";

    print("% is the code of %\n", letter, "A");
}
```

There is no separate character type. `#char "A"` is the number of that character, a `u8`, which is how text is stored, one byte at a time ([Arrays and strings](arrays-and-strings.md)).

## Converting between types

Jai does not convert between types behind your back when information could be lost. Assigning a `float` to an `int` is an error:

```jai compile_fail
#import "Basic";

main :: () {
    price := 9.99;
    cents: int = price * 100;
    print("%\n", cents);
}
```

The fix is to say what you mean with `cast`:

```jai
#import "Basic";

main :: () {
    price := 9.99;
    cents := cast(int) (price * 100);
    dollars := cast(int) price;
    print("% cents, % whole dollars\n", cents, dollars);
}
```

The compiler's message already suggested this, and said what it costs: `cast(int)` drops the fraction, so `9.99` becomes `9` dollars.

Conversions that cannot lose anything, such as `u8` to `int` or `int` to `float64`, happen on their own. `xx` is a cast to whatever type the place needs, for when spelling the type out adds nothing: `small: u8 = xx some_int;`. A cast to a narrower integer is checked at run time in debug builds; [casts and conversions](../language/casts-and-conversions.md) has the rules.

## Printing values

`print` formats any value: numbers, booleans, strings, and the structs and arrays of later chapters. A `%` followed by a number picks an argument by position, and the `format*` procedures change how a number is shown.

```jai
#import "Basic";

main :: () {
    print("%2 before %1\n", "first", "second");
    print("[%]\n", formatInt(42, minimum_digits = 5));
    print("[%]\n", formatInt(255, base = 16));
    print("[%]\n", formatFloat(3.14159, trailing_width = 2));
}
```

`print` returns nothing. To keep the text instead, `tprint` returns it as a string, and [Memory and allocators](memory.md) explains where that string lives.

The reference pages go further: [declarations and constants](../language/declarations-and-constants.md), [numbers](../language/numbers.md), and [operators](../language/operators.md).
