# Running code while compiling

The calculator has no tests: the only check that `1 + 2 * 3` is 7 is reading what `main` prints, so a change that breaks precedence ships unless someone looks. And `FUNCTIONS` lists every builtin next to its procedure. The compiler can run any Jai code while it compiles, the calculator included, so it can check the calculator's answers before the program exists and write the function table from a list of names.

The procedures you call at run time can also compute a table, check an assumption or write new declarations. The directives that do it are `#run`, `#assert`, `#if` and `#insert`.

## `#run`

`#run` runs an expression during compilation and puts the result into the program as a constant:

```jai
#import "Basic";

power :: (base: int, exponent: int) -> int {
    result := 1;
    for 1..exponent result *= base;
    return result;
}

KILOBYTE :: #run power(2, 10);

POWERS_OF_TEN :: #run -> [5] int {
    table: [5] int;
    for *table it.* = power(10, it_index);
    return table;
};

main :: () {
    print("2 ^ 10 is %\n", KILOBYTE);
    print("powers of ten: %\n", POWERS_OF_TEN);
}
```

`power` is a normal procedure, and `main` could call it too. When `#run` calls it, the compiler runs it in its interpreter and stores the number, so the finished program contains `1024` and no loop. The `-> [5] int { ... }` form is a procedure written in place, for a value that takes a few lines to compute.

A `#run` can print. That output appears while compiling, before the program runs:

```jai
#import "Basic";

#run print("this prints while compiling\n");

main :: () {
    print("this prints when the program runs\n");
}
```

Nothing limits `#run` to small helpers. `#run calculate("6 * 7", .[])` tokenizes, parses and evaluates while compiling, with the same allocator, arrays and strings it uses at run time.

## Checking assumptions

`#assert` stops the build when a condition known at compile time is false. With `#run` in the condition, it runs code and checks the result. Three of them run the calculator on expressions with known answers:

```jai program=calculator/compile-time.jai
// Checked while compiling: a change that breaks one of these stops the build.
#assert #run calculate("1 + 2 * 3", .[]) == 7;
#assert #run calculate("2 ^ 3 ^ 2", .[]) == 512;
#assert #run calculate("max(1, 5, 2) - abs(0 - 3)", .[]) == 2;
```

Here someone rewrote the `POWER` case of `apply` and started the loop at 0:

```jai compile_fail program=calculator/fails/compile-time.jai
apply :: (op: Operator, a: int, b: int) -> int {
    if #complete op == {
        case .ADD; return a + b;
        case .SUBTRACT; return a - b;
        case .MULTIPLY; return a * b;
        case .DIVIDE; return a / b;
        case .POWER;
            result := 1;
            for 0..b result *= a;

            return result;
    }

    return 0;
}
```

The build stops at the assertion, and no program with the bug is written. Change `0..b` to `1..b` and it builds. A line like this for each expression whose answer is known makes them tests that run on every build.

`#assert` also suits facts other code depends on, such as `#assert size_of(Token) == 32;` for a struct written to a file.

## Choosing code with `#if`

`#if` takes a constant condition, keeps one branch and drops the other before type checking. The dropped branch may name procedures that do not exist for this target, so `#if OS == .WINDOWS` is how code picks a system API. Unlike a runtime `if`, `#if` does not open a scope: a declaration in the kept branch is declared in the surrounding scope, at file level too:

```jai
#import "Basic";

#if OS == .WASM {
    PLATFORM :: "a WebAssembly runtime";
    NEWLINE :: "\n";
} else #if OS == .WINDOWS {
    PLATFORM :: "Windows";
    NEWLINE :: "\r\n";
} else {
    PLATFORM :: "a Unix-like system";
    NEWLINE :: "\n";
}

main :: () {
    print("The calculator runs on %%", PLATFORM, NEWLINE);
}
```

Examples in this book run in your browser as WebAssembly, so the first branch is the one compiled here. `OS` and `CPU` describe the target; a build for another machine ([Other targets](other-targets.md)) compiles the branch for that machine. Any constant works as a condition, including one a `#run` computed and the module parameters of [Files and modules](modules.md). `SHOW_TOKENS :: false;` at the top of the calculator decides whether `calculate` prints its tokens. Set it to `true` and Run to see them:

```jai program=calculator/compile-time.jai
calculate :: (source: string, variables: [] Variable) -> result: int, error: string {
    tokens := tokenize(source);

    defer array_free(tokens);

    #if SHOW_TOKENS {
        for tokens print("% `%`\n", it.kind, it.text);
    }

    parser := Parser.{ tokens = tokens, variables = variables };
    tree := parse_expression(*parser);

    if tree && peek(*parser).kind != .END fail(*parser, "expected an operator");
    if parser.error return 0, format_error(source, parser.error_at, parser.error);

    return evaluate(tree), "";
}
```

`#if` also takes a value and cases, like the switch form of `if` in [Switches, loops and `defer`](control-flow.md). The matching case is kept and the rest are dropped. A bare `case;` is the default wherever it is written, and `#through;` runs on into the next case. `#if OS == { ... }` has one case per system:

```jai
#import "Basic";

#if OS == {
    case .WASM;
        PLATFORM :: "a WebAssembly runtime";
    case .WINDOWS;
        PLATFORM :: "Windows";
    case;
        PLATFORM :: "a Unix-like system";
}

DETAIL :: 2;

#if DETAIL == {
    case 1;
        LABEL :: "short";
    case 2;
        #through;
    case 3;
        LABEL :: "long";
    case;
        LABEL :: "unknown";
}

main :: () {
    print("The calculator runs on %, with % output\n", PLATFORM, LABEL);
}
```

`DETAIL` is 2, which runs through into the declaration of case 3, so this prints `The calculator runs on a WebAssembly runtime, with long output`.

## Writing code with `#insert`

`#insert` takes a string or a piece of code and compiles it as if you had typed it in that place. Together with `#run` it lets a procedure write declarations. The function table comes from a list of names, each of which needs a procedure `builtin_<name>`:

```jai program=calculator/compile-time.jai
// Each name needs a procedure builtin_<name>.
FUNCTION_NAMES :: string.["max", "min", "abs"];

function_table :: () -> string {
    builder: String_Builder;

    append(*builder, "FUNCTIONS :: Function.[\n");
    for FUNCTION_NAMES print_to_builder(*builder, "    .{ \"%1\", builtin_%1 },\n", it);

    append(*builder, "];\n");

    return builder_to_string(*builder);
}

#insert #run function_table();
```

A name with no `builtin_` procedure is now an error at compile time, pointing into the generated text. Error messages that point into generated text are harder to read than ones that point into a file, so use string generation only when a polymorphic procedure or a `#if` can't do the job. The list still has to be kept in step with the procedures; [Metaprograms](metaprograms.md) removes it.

## Code values and metaprograms

`#insert` also takes a `Code` value: a piece of syntax that has been parsed but not compiled into the program yet. Procedures that take and insert code are macros, the subject of [Macros and custom iteration](macros.md). Generating code from the description of a type is in [Type info and generated code](type-info.md), and [Compile-time execution](../spec/compile-time/compile-time-execution.md) covers what a `#run` may and may not do. `#run` can also take over the build itself: choose what to compile, set the compiler's options and read every declaration as it is checked. A program that does this is a metaprogram ([Metaprograms](metaprograms.md)).

The parser has grown repetitive. After nearly every call it checks for a null node and returns null itself, and after every expected token it checks the kind, fails, or moves on. Printing a tree to see what the parser built would need another switch over the node kinds, like `evaluate`'s. The next chapter folds both into macros.
