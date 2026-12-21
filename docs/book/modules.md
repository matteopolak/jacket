# Files and modules

The calculator is close to three hundred lines in one file, and a program that wants to evaluate an expression has to copy all of them. A module is a set of Jai files compiled together under one name, which any program can import, so the calculator can become one. `Basic`, imported by every program so far, is a module too.

## Importing a module

`#import "Name"` makes a module's exported names visible in the file that wrote it. Giving the import a name keeps those names behind a prefix instead:

```jai
#import "Basic";
Math :: #import "Math";

main :: () {
    print("%\n", Math.sqrt(2.0));
    print("%\n", Math.PI);
}
```

A named import is useful when two modules both have a `sqrt`, or when you want a reader to see where a name comes from. The [module list](../../stdlib/) shows everything the standard library has.

## Writing a module

The compiler looks for a module first in a `modules` folder next to the importing file, then in the folders passed with `-I` or set in `jacket.toml`, then in the standard library. A module is either `modules/Calc.jai` or a folder `modules/Calc/` whose entry is `module.jai`. The calculator becomes a folder:

```text
calc/
  main.jai
  modules/Calc/
    module.jai      calculate, Variable, Named, Builtin
    tokenize.jai    Token, tokenize
    parse.jai       the nodes, Parser, the parse procedures, format_error
    evaluate.jai    FUNCTIONS, the builtins, precedence, evaluate, apply
```

`#load` adds a file to the module that loads it. Its declarations are visible everywhere in the module, as if they had been written in the first file, and a path in `#load` is relative to the file that wrote it. `module.jai` loads the other three and holds what programs use:

```jai fragment program=../examples/modules/calc/modules/Calc/module.jai
// Evaluates arithmetic with variables and functions: `calculate("2 * (width + 1)", variables)`.
#module_parameters(SHOW_TOKENS := false);

#import "Basic";

#load "tokenize.jai";
#load "parse.jai";
#load "evaluate.jai";

#add_context calc_trace: bool;

// One entry of a table looked up by name.
Named :: struct(T: Type) {
    name: string;
    value: T;
}

Builtin :: #type (args: [] int) -> int;

Variable :: Named(int);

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

#scope_module

Function :: Named(Builtin);

find :: (table: [] Named($T), name: string) -> value: T, found: bool {
    for table if it.name == name return it.value, true;
    return .{}, false;
}
```

`tokenize.jai`, `parse.jai` and `evaluate.jai` hold the code from [Polymorphism](polymorphism.md) unchanged. None of them imports `Basic`: `module.jai` did, and all four files are one module.

The program is now short:

```jai fragment program=../examples/modules/calc/main.jai
#import "Basic";
#import "Calc";

main :: () {
    variables := Variable.[.{ "width", 12 }, .{ "height", 5 }];

    for string.["max(width, height) - min(width, height)", "abs(3 - width) * 2", "sqrt(4)"] {
        result, error := calculate(it, variables,, temp);
        if error print("%:\n%\n", it, error);
        else print("% = %\n", it, result);
        reset_temporary_storage();
    }
}
```

`jacket run` builds and runs a single file when you pass its path:

```console cwd=../examples/modules/calc
$ jacket run main.jai
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  front end                 15 ms   36%
  prepare output           1.7 ms    4%
  codegen                  6.6 ms   16%  cranelift 0.134.4 · 10 threads
  link                      18 ms   43%  ld 27106.1 (Apple)
  output                 target/out/host/debug/main
✓ built debug [unoptimized] in 0.04 s
  running    target/out/host/debug/main
max(width, height) - min(width, height) = 7
abs(3 - width) * 2 = 18
sqrt(4):
  sqrt(4)
  ^^^^ unknown function
```

## Deciding what a module exports

A program that imports `Calc` needs `calculate`, `Variable` and the types they mention, not the tokenizer or the parser. Everything is exported unless a scope directive says otherwise. `module.jai` puts `#scope_module` before `find`, and each of the other three files starts with it:

```jai fragment program=../examples/modules/calc/modules/Calc/tokenize.jai
#scope_module

Token_Kind :: enum {
    END;
    NUMBER;
    NAME;
    OPERATOR;
    LEFT_PAREN;
    RIGHT_PAREN;
    COMMA;
    UNKNOWN;
}
```

So the tokenizer is visible to the module's own files and to no importer. Try calling it from outside:

```jai fragment program=../examples/modules/calc/private.jai
#import "Basic";
#import "Calc";

main :: () {
    tokens := tokenize("1 + 2");
    print("%\n", tokens);
}
```

```console cwd=../examples/modules/calc fails
$ jacket run private.jai
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  front end                 15 ms  100%
× failed in front end after 0.22 s  1 error

error[unknown-identifier]: unknown identifier `tokenize`
   ╭─[private.jai:5:15]
 4 │ main :: () {
 5 │     tokens := tokenize("1 + 2");
   ·               ━━━━━━━━ not found in this scope
 6 │     print("%\n", tokens);
   ╰─
```

That leaves the module free to rename or rewrite its parser without breaking a program that uses it. There are three scopes. `#scope_export` is the default and visible to importers. `#scope_module` is visible to every file of the module but not to importers, which is the right place for helpers shared between a module's files. `#scope_file` is visible to one file. A scope directive applies to the declarations after it in the same file, until the next one. The [scoping reference](../spec/basics/scopes.md) has the details.

## Module parameters

A module can take parameters, set at the import. `#module_parameters` declares them with defaults, and code in the module reads them as constants, often with `#if`. `Calc` has one, `SHOW_TOKENS`, and `calculate` prints its tokens when it is set. Without it the printing is not compiled at all:

```jai fragment program=../examples/modules/calc/tokens.jai
#import "Basic";
#import "Calc"(SHOW_TOKENS = true);

main :: () {
    result, _ := calculate("2 * (width + 1)", .[.{ "width", 4 }]);
    print("= %\n", result);
}
```

```console cwd=../examples/modules/calc
$ jacket run tokens.jai
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  front end                 15 ms   36%
  prepare output           1.7 ms    4%
  codegen                  7.8 ms   18%  cranelift 0.134.4 · 10 threads
  link                      18 ms   42%  ld 27106.1 (Apple)
  output                 target/out/host/debug/tokens
✓ built debug [unoptimized] in 0.05 s
  running    target/out/host/debug/tokens
NUMBER `2`
OPERATOR `*`
LEFT_PAREN `(`
NAME `width`
OPERATOR `+`
NUMBER `1`
RIGHT_PAREN `)`
END ``
= 10
```

Each set of values makes a separate copy of the module, so one program can import `Calc` twice with different settings. The copies do not share their types: a `Variable` of one is not a `Variable` of the other. `G :: #import "Calc"(SHOW_TOKENS = true);` keeps a copy behind a name, and `using,only(calculate) C :: #import "Calc";` brings only `calculate` into the file unprefixed. [Modules and imports](../spec/modules/imports.md) lists every form of `#import`, and [module parameters](../spec/modules/imports.md) covers how they are matched.

## Other ways to name a module

### Parentheses around the string

> [!SPECULATIVE]

`#import` and `#load` accept their string in parentheses, as in `#import("Math");` and `#load("tokenize.jai");`. The two forms mean the same.

### A file naming its own module

A file can name its own module with `#this` at the top level, which is how a module refers to itself from inside:

```jai
#import "Basic";

This_Module :: #this;

answer :: 42;

main :: () {
    print("%\n", This_Module.answer);
}
```

### Using a module inside a struct

> [!SPECULATIVE]

`using` with a module inside a struct body makes the module's names visible to the struct's own procedures, including with `,only(...)`. The module is imported by a constant in the struct, like any other struct constant:

```jai
#import "Basic";

Point :: struct {
    x, y: float;

    M :: #import "Math";
    using,only(sqrt) M;

    length :: (p: Point) -> float {
        return sqrt(p.x * p.x + p.y * p.y);
    }
}

main :: () {
    print("%\n", Point.length(.{ 3, 4 }));
}
```

A module imported at file scope, `M :: #import "Math";` above the struct, works the same way.

The calculator is the module `Calc` in `docs/examples/modules/calc/modules/Calc/`, with `calculate` as its interface and everything else private to it. Its code is unchanged since [Polymorphism](polymorphism.md), so two problems remain: `FUNCTIONS` repeats the name of every builtin, and the only check that the answers are right is reading what a program prints. The next chapter fixes both while compiling. Its examples go back to one file so that they run on this page.
