# Procedures and multiple results

The first version does everything in one loop: it reads digits, recognizes operators and keeps the total. Reading belongs in a procedure, `next_token`, that finds the next token in the source. A token is several things at once: its kind, its value if it is a number, and where the token after it starts. In Jai a procedure can return all of them.

## Declaring a procedure

A procedure is a constant whose value is a procedure literal: the parameters in parentheses, the result after `->`, then the body.

```jai
#import "Basic";

main :: () {
    for "1 + 2 * x" print("% ", is_operator(it));
    print("\n");
}

is_operator :: (c: u8) -> bool {
    return c == #char "+" || c == #char "-" || c == #char "*" || c == #char "/";
}
```

`is_operator` is declared after `main` and that is fine. Parameters are passed by value. A struct or array parameter cannot be assigned to inside the procedure; to change the caller's value, take a pointer, as [Structs, enums and unions](structs-and-enums.md) shows.

## Several results

List several result types after `->` and return as many values, separated by commas. The caller assigns them to as many variables as it wants, from the left, and drops the rest. Giving the results names in the header documents what each one is:

```jai
#import "Basic";

// The kind of the token at `pos` (the operator's character, `0` for a number,
// 0 at the end), its value, and where the next token starts.
next_token :: (source: string, pos: int) -> kind: u8, value: int, next: int {
    i := pos;
    while i < source.count && source[i] == #char " " i += 1;
    if i == source.count return 0, 0, i;

    if !is_digit(source[i]) return source[i], 0, i + 1;

    value := 0;
    while i < source.count && is_digit(source[i]) {
        value = value * 10 + (source[i] - #char "0");
        i += 1;
    }

    return #char "0", value, i;
}

main :: () {
    source := "12 + 345";

    kind, value, next := next_token(source, 0);
    print("kind '%', value %, next at %\n", string.{ 1, *kind }, value, next);

    kind, _, next = next_token(source, next); // skip the value with _
    print("kind '%', next at %\n", string.{ 1, *kind }, next);

    only_kind := next_token(source, next); // the other two are dropped
    print("kind '%'\n", string.{ 1, *only_kind });
}
```

This is not a tuple: nothing is allocated or packed, and there is no value that holds all three results. They go straight into the variables of the call. `is_digit` comes from `Basic`.

The usual way to report failure in Jai is a value together with whether it worked. The calculator's `evaluate` returns the result and `ok`. Jacket adds `#must` after a result type, and dropping that result is then a compile error, which suits an `ok` flag that should never be ignored:

```jai compile_fail
#import "Basic";

evaluate :: (source: string) -> result: int, ok: bool #must {
    if source == "" return 0, false;
    return 42, true;
}

main :: () {
    result := evaluate("");
    print("%\n", result);
}
```

Write `result, ok := ...` or `result, _ := ...` to compile it. Results can also be assigned to existing variables and struct members, in the same statement as new ones: `found:, config.port = lookup(...)` declares `found` and writes `config.port`.

## Default and named arguments

A parameter with a default can be left out of a call. Any argument can be passed by name, and a named argument can skip earlier parameters that have defaults. The calculator gets a `trace` switch that prints each step, off unless a caller asks for it:

```jai
#import "Basic";

evaluate :: (source: string, trace := false, indent := "  ") -> int {
    if trace print("%evaluating %\n", indent, source);
    return 42;
}

main :: () {
    evaluate("6 * 7");
    evaluate("6 * 7", true);
    evaluate("6 * 7", indent = "> ", trace = true);
}
```

`trace := false` takes the parameter's type from its default, the same way `:=` does for variables.

## Any number of arguments

`..T` as a parameter takes any number of arguments, which arrive as an array view `[] T`. `run` takes every source to evaluate. Parameters with defaults may follow it, set by name. An existing array passes its elements with `..` in front:

```jai
#import "Basic";

run :: (sources: ..string, trace := false) {
    print("sources: %, trace: %\n", sources.count, trace);
    for sources print("  %\n", it);
}

main :: () {
    run("1 + 1", "2 * 3");
    run("8 / 2", trace = true);

    saved := string.["10 - 4", "7"];
    run(..saved);
}
```

`print` itself is declared this way, with `..Any` so it takes values of every type. `Any` carries a value's type with a pointer to it ([Type info and generated code](type-info.md)).

## Overloading

Several procedures can share a name when their parameters differ. The compiler picks the one whose parameters fit the call, and reports an error when none fits or two fit equally well. The calculator prints a result or an error message through one name:

```jai
#import "Basic";

show :: (source: string, result: int) {
    print("% = %\n", source, result);
}

show :: (source: string, error: string) {
    print("%: %\n", source, error);
}

main :: () {
    show("6 * 7", 42);
    show("4 $ 4", "not an expression");
}
```

## No closures

A procedure can be declared inside another one, which keeps a helper next to its one user. It sees constants, types and globals, but not the locals of the procedure around it. A helper inside `next_token` that looks at the current character cannot reach `source` or `i`:

```jai compile_fail
#import "Basic";

next_number :: (source: string, pos: int) -> int {
    i := pos;

    at_digit :: () -> bool {
        return i < source.count && is_digit(source[i]);
    }

    value := 0;
    while at_digit() {
        value = value * 10 + (source[i] - #char "0");
        i += 1;
    }
    return value;
}

main :: () {
    print("%\n", next_number("123", 0));
}
```

The fix is to pass `source` and `i` as parameters. A procedure in Jai is a plain address in memory with no hidden environment, so storing one or calling it costs no more than a direct call through a pointer. Code that needs to reach the caller's variables is a macro, the subject of [Macros and custom iteration](macros.md).

## Procedures as values

A procedure type is written like a header: `(int, int) -> int`. Procedures can be stored, passed and returned like any other value, and `(a, b) => a + b` is a short procedure literal that takes its types from where it goes. The calculator maps each operator character to the procedure that applies it:

```jai
#import "Basic";

Operator :: #type (int, int) -> int;

operator_for :: (c: u8) -> apply: Operator, ok: bool {
    if c == #char "+" return (a, b) => a + b, true;
    if c == #char "-" return (a, b) => a - b, true;
    if c == #char "*" return (a, b) => a * b, true;
    if c == #char "/" return (a, b) => a / b, true;
    return null, false;
}

main :: () {
    apply, ok := operator_for(#char "*");
    print("6 * 7 = %\n", apply(6, 7));

    _, ok = operator_for(#char "$");
    print("$ is an operator: %\n", ok);
}
```

`#type` marks the right side of `Operator ::` as a type rather than the start of a procedure literal. Like nested procedures, `(a, b) => a + b` captures nothing.

## calc so far

`evaluate` reads a number, then pairs of an operator and a number, and applies each operator to the total. `next_token` does the reading, `operator_for` turns a character into arithmetic, and `run` evaluates any number of sources:

```jai
#import "Basic";

Operator :: #type (int, int) -> int;

main :: () {
    run("12 + 30 - 2", "6 * 7", "1 + 2 * 3", "4 $ 4", "2 +");
    run("8 / 2 / 2", trace = true);
}

run :: (sources: ..string, trace := false) {
    for sources {
        result, ok := evaluate(it, trace);
        if ok show(it, result);
        else show(it, "not an expression");
    }
}

show :: (source: string, result: int) {
    print("% = %\n", source, result);
}

show :: (source: string, error: string) {
    print("%: %\n", source, error);
}

evaluate :: (source: string, trace := false) -> result: int, ok: bool #must {
    kind, value, pos := next_token(source, 0);
    if kind != #char "0" return 0, false;
    total := value;

    while true {
        kind, _, pos = next_token(source, pos);
        if kind == 0 break;

        apply, is_operator := operator_for(kind);
        if !is_operator return 0, false;

        kind, value, pos = next_token(source, pos);
        if kind != #char "0" return 0, false;

        total = apply(total, value);
        if trace print("  % -> %\n", value, total);
    }

    return total, true;
}

// The kind of the token at `pos` (the operator's character, `0` for a number,
// 0 at the end), its value, and where the next token starts.
next_token :: (source: string, pos: int) -> kind: u8, value: int, next: int {
    i := pos;
    while i < source.count && source[i] == #char " " i += 1;
    if i == source.count return 0, 0, i;

    if !is_digit(source[i]) return source[i], 0, i + 1;

    value := 0;
    while i < source.count && is_digit(source[i]) {
        value = value * 10 + (source[i] - #char "0");
        i += 1;
    }

    return #char "0", value, i;
}

operator_for :: (c: u8) -> apply: Operator, ok: bool {
    if c == #char "+" return (a, b) => a + b, true;
    if c == #char "-" return (a, b) => a - b, true;
    if c == #char "*" return (a, b) => a * b, true;
    if c == #char "/" return (a, b) => a / b, true;
    return null, false;
}
```

`4 $ 4` and `2 +` are now reported instead of skipped. `1 + 2 * 3` gives 9, because operators are applied from left to right; [Structs, enums and unions](structs-and-enums.md) fixes that with a tree. A token's kind is a character, so `#char "0"` for a number and `0` for the end are one typo away from a bug. `operator_for` is a chain of `if`s that the compiler does not check: an operator added to `next_token` and forgotten here is only found by running the program. The next chapter replaces both with an enum and a switch the compiler checks.

The [procedures reference](../language/procedures.md) covers overload ranking, `#caller_location` and calling conventions.
