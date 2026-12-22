# Procedures and multiple results

The calculator from [Basics](first-look.md) works through its input from left to right, which stops being good enough once there's multiplication, since `2 + 3 * 4` ought to be 14. We also want parentheses, decimal results from division, and more than one line of input, which together are far too much for a single loop in `main`.

The new version is organised around the way arithmetic is usually described: a sum is made of products joined by `+` and `-`, a product is made of values joined by `*` and `/`, and a value is either a number or a whole sum in parentheses. Each of those becomes a procedure that reads its part of the input, and because `read_sum` only ever sees complete products, the precedence takes care of itself.

## Declaring a procedure

Parameters go in parentheses, each written as `name: type`, and the return type follows an arrow. A small one that all the reading procedures rely on steps over spaces:

```jai program=calculator/procedures.jai
skip_spaces :: (source: string, pos: int) -> int {
    next := pos;
    while next < source.count && source[next] == #char " " next += 1;
    return next;
}
```

Rather than keeping a current position somewhere global, the calculator passes positions around: every procedure that reads is told where to start and reports where it stopped. You can declare procedures in any order, so it's fine that `skip_spaces` appears near the bottom of the file and is used near the top.

## Returning more than one value

Reporting where it stopped is awkward if a procedure can only return one thing, since what we really want from reading a number is the number *and* the position after it. In Jai you simply list both after the arrow:

```jai program=calculator/procedures.jai
// The number that starts at `pos`, and the position just after it.
read_number :: (source: string, pos: int) -> value: float64, next: int {
    value: float64;
    next := pos;

    while next < source.count && is_digit(source[next]) {
        value = value * 10 + (source[next] - #char "0");
        next += 1;
    }

    return value, next;
}
```

The names `value` and `next` in the signature are optional, but they're worth writing when two results could be confused for one another. A caller takes the results with a declaration like `value, next := read_number(source, start);`, and can put `_` in place of one it has no use for, or leave off trailing ones altogether.

The results aren't bundled into a value of their own, so you can't store the pair in a single variable, or hand both on to another call as two arguments. When results need to travel together like that, a struct is the thing to use, and we'll get to those soon.

`read_value` is built on top of this, and has a third result to say whether there was anything sensible to read:

```jai program=calculator/procedures.jai
// A value is a number, or a whole sum in parentheses.
read_value :: (source: string, pos: int, trace: bool) -> value: float64, next: int, ok: bool {
    start := skip_spaces(source, pos);
    if start == source.count return 0, start, false;

    if source[start] == #char "(" {
        value, next, ok := read_sum(source, start + 1, trace);
        close := skip_spaces(source, next);
        if !ok || close == source.count || source[close] != #char ")" return 0, close, false;

        return value, close + 1, true;
    }

    value, next := read_number(source, start);

    return value, next, next > start;
}
```

## Procedures as values

Reading a sum and reading a product turn out to be the same job: read an operand, and for as long as the next character is one of your operators, read another and combine the two. The only differences are which operators to look for and what counts as an operand, so both can be parameters of a single procedure. The second of those takes a little more thought, because what we have to pass in is a procedure.

A procedure is a value like any other, and its type is written the way its declaration would be, without a body. Giving the type a name with `#type` keeps the signatures readable:

```jai program=calculator/procedures.jai
Reader :: #type (source: string, pos: int, trace: bool) -> float64, int, bool;
```

Since `read_product` and `read_value` both have exactly this shape, either can be passed wherever a `Reader` is expected, just by naming it:

```jai program=calculator/procedures.jai
// A sum is made of products, joined by `+` and `-`.
read_sum :: (source: string, pos: int, trace: bool) -> value: float64, next: int, ok: bool {
    return read_chain(source, pos, trace, "+-", read_product);
}

// A product is made of values, joined by `*` and `/`.
read_product :: (source: string, pos: int, trace: bool) -> value: float64, next: int, ok: bool {
    return read_chain(source, pos, trace, "*/", read_value);
}

// Reads operands with `read_operand` for as long as one of `operators` joins them.
read_chain :: (source: string, pos: int, trace: bool, operators: string, read_operand: Reader) -> value: float64, next: int, ok: bool {
    value, next, ok := read_operand(source, pos, trace);

    while ok {
        at := skip_spaces(source, next);
        if at == source.count || !contains(operators, source[at]) break;

        right: float64;
        right, next, ok = read_operand(source, at + 1, trace);
        if !ok break;

        value = apply(source[at], value, right);
        if trace print("  % = %\n", trim(slice(source, pos, next - pos)), value);
    }

    return value, next, ok;
}
```

`contains`, `slice` and `trim` come from the `String` module. Calling through `read_operand` looks like calling anything else, and the recursion closes when `read_value` meets a `(` and goes back to `read_sum`.

Short procedures that are only passed along don't need a name or written types. A lambda such as `x => x * 10` takes its parameter and return types from the place it's used:

```jai
#import "Basic";

apply_twice :: (f: (int) -> int, x: int) -> int {
    return f(f(x));
}

main :: () {
    print("%\n", apply_twice(x => x * 10, 7));
}
```

## Results that can't be ignored

The top of the parser is `evaluate`, which also has to check that nothing was left over, so that `2 3` is rejected instead of being read as 2:

```jai program=calculator/procedures.jai
evaluate :: (source: string, trace := false) -> value: float64, ok: bool #must {
    value, next, ok := read_sum(source, 0, trace);
    all_read := skip_spaces(source, next) == source.count;

    return value, ok && all_read;
}
```

When `ok` is false the value means nothing, and `#must` makes the compiler hold callers to that. If you try to take the value and leave `ok` behind, you get an error:

```jai compile_fail program=calculator/fails/procedures.jai
run :: (sources: ..string, trace := false) {
    for sources {
        value := evaluate(it, trace);
        show(it, value);
    }
}
```

## Default and named arguments

`trace := false` in `evaluate` gives the parameter a default, which also supplies its type, so a call only has to mention it when it wants something different. Any argument can be passed by name, and doing so is a kindness with a `bool`, where `evaluate(line, true)` would leave a reader guessing:

```jai program=calculator/procedures.jai
main :: () {
    run("2 + 3 * 4", "10 / 4", "(1 + 2) * 3", "7 $ 2", "2 *");
    run("(8 - 2) / 3 + 1", trace = true);
}
```

The second call prints each step as it's worked out. Notice how `trace` has to be handed down through every reading procedure to reach the one line in `read_chain` that looks at it, which is tiresome, and Jai has a better answer to it in [the context](memory.md).

A default can be any expression, and it's evaluated at the call. One special value, `#caller_location`, gives the procedure the file and line it was called from, which is handy for your own logging and checking procedures:

```jai
#import "Basic";

expect :: (ok: bool, message: string, location := #caller_location) {
    if !ok print("line %: %\n", location.line_number, message);
}

main :: () {
    expect(1 + 1 == 2, "addition is broken");
    expect(10 / 4 == 2.5, "integer division rounds toward zero");
}
```

## Any number of arguments

`run` accepts however many strings you care to give it, because of the `..` in front of the type:

```jai program=calculator/procedures.jai
run :: (sources: ..string, trace := false) {
    for sources {
        value, ok := evaluate(it, trace);
        if ok show(it, value);
        else show(it, "not an expression");
    }
}
```

Inside the procedure, `sources` is an array of strings. Parameters can follow a variadic one as long as they have defaults, and since the variadic parameter would otherwise swallow them, you pass those by name. If the values are already in an array, `run(..lines)` spreads it out into the arguments.

## Overloading

Two procedures can share a name if their parameters differ, and the compiler picks between them by the types at each call. The calculator uses this for `show`, which prints either a result or a complaint:

```jai program=calculator/procedures.jai
show :: (source: string, value: float64) {
    print("% = %\n", source, value);
}

show :: (source: string, problem: string) {
    print("%: %\n", source, problem);
}
```

Only the parameters count, so two procedures that differ in nothing but what they return will clash.

## Nested procedures

A procedure can be declared inside another one, which keeps a helper next to its only user. It is not a closure, however. It can see the constants around it, but not the local variables, so anything it needs from them has to be passed in:

```jai compile_fail
#import "Basic";

main :: () {
    limit := 10;

    too_big :: (n: int) -> bool {
        return n > limit;
    }

    print("%\n", too_big(12));
}
```

Declaring `limit :: 10;` instead makes this compile.

## Deprecating a procedure

When you replace a procedure that other code still calls, `#deprecated` lets the old one go on working while warning anyone who uses it, with a message of your choosing:

```jai
#import "Basic";

add :: (values: ..int) -> int {
    total := 0;
    for values total += it;
    return total;
}

add_two :: (a: int, b: int) -> int #deprecated "use add" {
    return add(a, b);
}

main :: () {
    print("%\n", add_two(1, 2));
}
```

The [procedures reference](../spec/procedures/procedures.md) goes further into overload resolution, `#caller_location` and calling conventions.
