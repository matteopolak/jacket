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

List several result types after `->` and return as many values, separated by commas. Giving the results names in the header documents what each one is. `next_token` returns a token's kind, its value if it is a number, and where the token after it starts:

```jai program=calculator/procedures.jai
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
```

`is_digit` comes from `Basic`. The caller assigns the results to as many variables as it wants, from the left, and drops the rest; `_` skips one. `evaluate` reads a number, then pairs of an operator and a number, and applies each operator to the total. It skips the value of an operator token:

```jai program=calculator/procedures.jai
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
```

This is not a tuple: nothing is allocated or packed, and there is no value that holds all three results. They go straight into the variables of the call. Results can also be assigned to existing variables and struct members, in the same statement as new ones: `found:, config.port = lookup(...)` declares `found` and writes `config.port`.

The usual way to report failure in Jai is a value together with whether it worked, like `evaluate`'s `result` and `ok`. Jacket adds `#must` after a result type, and dropping that result is then a compile error, which suits an `ok` flag that should never be ignored. A `run` that keeps only the result does not compile:

```jai compile_fail program=calculator/fails/procedures.jai
run :: (sources: ..string, trace := false) {
    for sources {
        result := evaluate(it, trace);
        show(it, result);
    }
}
```

Write `result, ok := ...` or `result, _ := ...` to compile it.

## Default and named arguments

A parameter with a default can be left out of a call. Any argument can be passed by name, and a named argument can skip earlier parameters that have defaults. `evaluate` and `run` take a `trace` switch that prints each step, off unless a caller asks for it:

```jai program=calculator/procedures.jai
main :: () {
    run("12 + 30 - 2", "6 * 7", "1 + 2 * 3", "4 $ 4", "2 +");
    run("8 / 2 / 2", trace = true);
}
```

`trace := false` takes the parameter's type from its default, the same way `:=` does for variables.

A default can be `#caller_location`, which is the place in the source where the procedure was called. A procedure that reports a problem can then say where the caller went wrong instead of where the report was written:

```jai
#import "Basic";

check :: (ok: bool, message: string, loc := #caller_location) {
    if ok return;
    print("line %: %\n", loc.line_number, message);
}

main :: () {
    check(1 + 1 == 2, "arithmetic broke");
    check(1 + 1 == 3, "the second check fails");
}
```

The second call is on line 10 of this program, so that is the line it prints.

## Retiring a procedure

`#deprecated "message"` after a procedure's return type keeps it compiling and adds a warning at each call, with the message. A procedure that has been replaced can stay for its old callers:

```jai
#import "Basic";

old_add :: (a: int, b: int) -> int #deprecated "use add" {
    return a + b;
}

add :: (a: int, b: int) -> int {
    return a + b;
}

main :: () {
    print("%\n", add(1, 2));
    print("%\n", old_add(1, 2));
}
```

Both calls print 3. The compiler also prints ``warning[deprecated_use]: `old_add` is deprecated: use add`` and points at the second call.

## Any number of arguments

`..T` as a parameter takes any number of arguments, which arrive as an array view `[] T`. `run` takes every source to evaluate, and its `trace` after them is set by name. An existing array passes its elements with `..` in front: `run(..saved)`.

```jai program=calculator/procedures.jai
run :: (sources: ..string, trace := false) {
    for sources {
        result, ok := evaluate(it, trace);
        if ok show(it, result);
        else show(it, "not an expression");
    }
}
```

`print` itself is declared this way, with `..Any` so it takes values of every type. `Any` carries a value's type with a pointer to it ([Type info and generated code](type-info.md)).

## Overloading

Several procedures can share a name when their parameters differ. The compiler picks the one whose parameters fit the call, and reports an error when none fits or two fit equally well. `run` prints a result or an error message through one name:

```jai program=calculator/procedures.jai
show :: (source: string, result: int) {
    print("% = %\n", source, result);
}

show :: (source: string, error: string) {
    print("%: %\n", source, error);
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

A procedure type is written like a header: `(int, int) -> int`. Procedures can be stored, passed and returned like any other value, and `(a, b) => a + b` is a short procedure literal that takes its types from where it goes. `operator_for` maps each operator character to the procedure that applies it:

```jai program=calculator/procedures.jai
Operator :: #type (int, int) -> int;

operator_for :: (c: u8) -> apply: Operator, ok: bool {
    if c == #char "+" return (a, b) => a + b, true;
    if c == #char "-" return (a, b) => a - b, true;
    if c == #char "*" return (a, b) => a * b, true;
    if c == #char "/" return (a, b) => a / b, true;

    return null, false;
}
```

`#type` marks the right side of `Operator ::` as a type rather than the start of a procedure literal. Like nested procedures, `(a, b) => a + b` captures nothing.

`4 $ 4` and `2 +` are now reported instead of skipped. `1 + 2 * 3` gives 9, because operators are applied from left to right; [Structs, enums and unions](structs-and-enums.md) fixes that with a tree. A token's kind is a character, so `#char "0"` for a number and `0` for the end are one typo away from a bug. `operator_for` is a chain of `if`s that the compiler does not check: an operator added to `next_token` and forgotten here is only found by running the program. The next chapter replaces both with an enum and a switch the compiler checks.

The [procedures reference](../spec/procedures/procedures.md) covers overload ranking, `#caller_location` and calling conventions.
