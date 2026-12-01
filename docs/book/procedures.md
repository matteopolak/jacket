# Procedures and multiple results

A Jai procedure can return several values without wrapping them in a struct or a tuple, and the caller decides how many of them it wants. Arguments can be named and left out, one name can cover several procedures, and procedures are values. What procedures cannot do is capture local variables.

## Declaring a procedure

A procedure is a constant whose value is a procedure literal: the parameters in parentheses, the result after `->`, then the body.

```jai
#import "Basic";

main :: () {
    print("a 3 by 4 room is % square meters\n", area(3, 4));
}

area :: (width: float, height: float) -> float {
    return width * height;
}
```

`area` is declared after `main` and that is fine. Parameters are passed by value. A struct or array parameter cannot be assigned to inside the procedure; to change the caller's value, take a pointer (`*Player`), as [Structs, enums and unions](structs-and-enums.md) shows.

## Several results

List several result types after `->` and return as many values, separated by commas. The caller assigns them to as many names as it wants, from the left, and drops the rest:

```jai
#import "Basic";

divide :: (a: int, b: int) -> int, int {
    return a / b, a % b;
}

main :: () {
    q, r := divide(17, 5);
    print("17 = 5 * % + %\n", q, r);

    only_q := divide(9, 2); // the remainder is dropped
    print("9 / 2 is %\n", only_q);

    _, rest := divide(10, 4); // skip the first with _
    print("10 mod 4 is %\n", rest);
}
```

This is not a tuple: nothing is allocated or packed, and there is no value that holds both results at once. The results go straight into the variables of the call.

The usual way to report failure in Jai is a value together with whether it worked. Name the results and the header documents itself:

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
    if !ok print("'x' is not a digit\n");
}
```

Results can also be assigned to existing variables and struct members, in the same statement as new ones: `found:, config.port = lookup(...)` declares `found` and writes `config.port`.

Jacket adds `#must` after a result type. Dropping that result is then a compile error, which suits an `ok` flag that should never be ignored:

```jai compile_fail
#import "Basic";

parse_digit :: (c: u8) -> value: int, ok: bool #must {
    if c < #char "0" || c > #char "9" return 0, false;
    return c - #char "0", true;
}

main :: () {
    value := parse_digit(#char "x");
    print("%\n", value);
}
```

Write `value, ok := ...` or `value, _ := ...` to compile it.

## Default and named arguments

A parameter with a default can be left out of a call. Any argument can be passed by name, and a named argument can skip earlier parameters that have defaults:

```jai
#import "Basic";

greet :: (name: string, greeting := "Hello", punctuation := ".") {
    print("%, %%\n", greeting, name, punctuation);
}

main :: () {
    greet("Ada");
    greet("Ada", "Welcome");
    greet("Ada", punctuation = "!"); // greeting keeps its default
    greet(punctuation = "?", name = "Grace");
}
```

`greeting := "Hello"` takes the parameter's type from its default, the same way `:=` does for variables.

## Any number of arguments

`..T` as the last parameter takes any number of arguments, which arrive as an array view `[] T`. An existing array passes its elements with `..` in front:

```jai
#import "Basic";

sum :: (values: ..int) -> int {
    total := 0;
    for values total += it;
    return total;
}

main :: () {
    print("%\n", sum());
    print("%\n", sum(1, 2, 3));

    scores := int.[10, 20, 30];
    print("%\n", sum(..scores));
}
```

`print` itself is declared this way, with `..Any` so it takes values of every type. `Any` carries a value's type with a pointer to it ([Type info and generated code](type-info.md)).

## Overloading

Several procedures can share a name when their parameters differ. The compiler picks the one whose parameters fit the call, and reports an error when none fits or two fit equally well:

```jai
#import "Basic";

describe :: (n: int) {
    print("the number %\n", n);
}

describe :: (s: string) {
    print("the text \"%\"\n", s);
}

describe :: (a: [] int) {
    print("% numbers\n", a.count);
}

main :: () {
    describe(42);
    describe("forty-two");
    describe(int.[1, 2, 3]);
}
```

## No closures

A procedure can be declared inside another one, which keeps a helper next to its one user. It sees constants, types and globals, but not the locals of the procedure around it:

```jai compile_fail
#import "Basic";

main :: () {
    limit := 10;

    clamp :: (x: int) -> int {
        if x > limit return limit;
        return x;
    }

    print("%\n", clamp(15));
}
```

The fix is to pass `limit` as a parameter, or to make it a constant (`limit :: 10;`). A procedure in Jai is a plain address in memory with no hidden environment, so storing one or calling it costs the same as in C. Code that needs to reach the caller's variables is a macro, the subject of [Macros and custom iteration](macros.md).

## Procedures as values

A procedure type is written like a header: `(int) -> int`. Procedures can be stored and passed like any other value. `x => x * 2` is a short procedure literal that takes its types from where it goes:

```jai
#import "Basic";

Transform :: #type (int) -> int;

apply_twice :: (f: Transform, x: int) -> int {
    return f(f(x));
}

double :: (x: int) -> int {
    return x * 2;
}

main :: () {
    print("%\n", apply_twice(double, 5));
    print("%\n", apply_twice(x => x + 3, 5));

    steps: [2] Transform = .[double, x => x - 1];
    for steps print("step %: %\n", it_index, it(10));
}
```

`#type` marks the right side of `Transform ::` as a type rather than the start of a procedure literal. Like nested procedures, `x => x + 3` captures nothing.

The [procedures reference](../language/procedures.md) covers overload ranking, `#caller_location` and calling conventions.
