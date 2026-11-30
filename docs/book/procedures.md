# Procedures

A procedure is a named piece of code that takes values and gives values back. `main` is one; this chapter writes others, and shows the features that keep calls short and clear: several results, default and named arguments, and overloading.

## Declaring and calling

A procedure is declared like any constant, with `::`. The parameter list goes in parentheses and the result type after `->`:

```jai
#import "Basic";

area :: (width: float, height: float) -> float {
    return width * height;
}

main :: () {
    print("a 3 by 4 room is % square meters\n", area(3, 4));
}
```

The order of declarations at file level does not matter. `area` could come after `main`, and procedures can call each other in any order. There are no header files or forward declarations.

Parameters cannot be assigned to. A procedure that wants to change its input makes a copy first, or takes a pointer to the caller's value ([Memory and allocators](memory.md)).

## Several results

A procedure can return more than one value. The caller takes as many as it wants, from the left:

```jai
#import "Basic";

divide :: (a: int, b: int) -> quotient: int, remainder: int {
    return a / b, a % b;
}

main :: () {
    q, r := divide(17, 5);
    print("17 = 5 * % + %\n", q, r);

    only_q := divide(9, 2);
    print("9 / 2 is %\n", only_q);
}
```

Naming the results (`quotient`, `remainder`) is optional. It documents what each one is, and the names show up in editor hovers.

A common use is a value together with whether it worked:

```jai
#import "Basic";

parse_digit :: (c: u8) -> value: int, ok: bool {
    if c < #char "0" || c > #char "9" return 0, false;
    return c - #char "0", true;
}

main :: () {
    value, ok := parse_digit(#char "7");
    print("'7': value %, ok %\n", value, ok);

    value, ok = parse_digit(#char "x");
    print("'x': value %, ok %\n", value, ok);
}
```

## Default and named arguments

A parameter with a value after `=` can be left out of a call. Any argument can be passed by name, which makes a call with several flags readable:

```jai
#import "Basic";

greet :: (name: string, greeting := "Hello", shout := false) {
    if shout print("%, %!!!\n", greeting, name);
    else print("%, %.\n", greeting, name);
}

main :: () {
    greet("Ada");
    greet("Ada", "Welcome");
    greet("Ada", shout = true);
}
```

`greeting := "Hello"` declares the parameter's type from its default, the same way `:=` does for variables.

## Overloading

Two procedures can share a name when their parameters differ. The compiler picks the one whose parameters fit the call:

```jai
#import "Basic";

describe :: (n: int) {
    print("the number %\n", n);
}

describe :: (s: string) {
    print("the text \"%\"\n", s);
}

describe :: (b: bool) {
    print("the truth value %\n", b);
}

main :: () {
    describe(42);
    describe("forty-two");
    describe(true);
}
```

When no overload fits, the error lists what was tried:

```jai compile_fail
#import "Basic";

describe :: (n: int) {
    print("the number %\n", n);
}

describe :: (s: string) {
    print("the text \"%\"\n", s);
}

main :: () {
    describe(4.2);
}
```

## Procedures inside procedures

A procedure can be declared inside another one. It is only visible there, which keeps a helper next to its one user. It cannot see the outer procedure's local variables: in Jai, a procedure only sees its parameters, its own locals, and constants and globals.

```jai
#import "Basic";

main :: () {
    clamp :: (x: int, low: int, high: int) -> int {
        if x < low return low;
        if x > high return high;
        return x;
    }

    for -5..15 {
        if it % 5 == 0 print("% -> %\n", it, clamp(it, 0, 10));
    }
}
```

## Procedures as values

A procedure is a value with a type, written like its header: `(int) -> int`. It can be stored in a variable or passed to another procedure.

```jai
#import "Basic";

apply_twice :: (f: (int) -> int, x: int) -> int {
    return f(f(x));
}

double :: (x: int) -> int {
    return x * 2;
}

main :: () {
    print("%\n", apply_twice(double, 5));
    print("%\n", apply_twice((x: int) -> int {
        return x + 3;
    }, 5));
}
```

The second call passes a procedure written right there, with no name. Like a local procedure, it cannot capture variables from where it is written.

The [procedures reference](../language/procedures.md) covers the rest: `inline`, calling conventions, variadic `..` parameters, and `#must` results. Macros, which can see the caller's variables, are in [macros](../language/macros-and-custom-iteration.md).
