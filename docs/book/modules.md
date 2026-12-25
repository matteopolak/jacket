# Files and modules

The calculator is now a few hundred lines in one file, and nearly all of them are about reading and evaluating an expression. The part that's about being a program, the input lines and the history, is `main`. Separating the two would leave something another program could use.

## Importing

We've been importing modules since the first chapter. A plain `#import "Math";` brings every name the module exports into your file. If you'd rather keep them behind a name, to avoid a clash or to make it obvious where something comes from, give the import one:

```jai
#import "Basic";
Math :: #import "Math";

main :: () {
    print("% %\n", Math.sqrt(2.0), Math.PI);
}
```

Besides the standard library, the compiler looks for modules in a `modules` folder next to the program, and in any folder added with `-import_dir`. A module is either a single file, `modules/Name.jai`, or a folder `modules/Name/` with a `module.jai` in it.

## A module for the calculator

The new layout is a folder of its own, with `main.jai` outside it:

```text
calc/
  main.jai
  modules/Calc/
    module.jai      calculate, Variable, Named, Builtin
    tokenize.jai    tokens and the tokenizer
    parse.jai       nodes, the parser and error messages
    evaluate.jai    the builtin functions and evaluation
```

`module.jai` is the file that `#import "Calc"` reads, and it pulls the others in with `#load`, which adds a file's declarations to whatever is loading it:

```jai fragment program=../examples/modules/calc/modules/Calc/module.jai
// Evaluates lines of arithmetic with variables, functions and earlier results.
#module_parameters(SHOW_TOKENS := false);

#import "Basic";
#import "Math";

#load "tokenize.jai";
#load "parse.jai";
#load "evaluate.jai";
```

`#import` and `#load` differ in what stays separate. An imported module is its own world, which sees only what it imports itself, while loaded files share one. It's why `evaluate.jai` can call `print` without importing anything.

The program is what's left over:

```jai fragment program=../examples/modules/calc/main.jai
#import "Basic";
#import "Calc";
#import "String";
```

```console cwd=../examples/modules/calc
$ jacket run main.jai
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  front end                 29 ms   35%
  compile-time code        1.1 ms    1%
  prepare output           3.2 ms    4%
  codegen                   18 ms   21%  direct · 10 threads
  link                      32 ms   39%  ld 27106.1 (Apple)
  output                 target/out/host/debug/main
✓ built debug [unoptimized] in 0.09 s
  running    target/out/host/debug/main
$1 = 14
$2 = 2.5
$3 = 11.5
$4 = 35
  2 * (3 +
          ^ expected a number
  depth + 1
  ^^^^^ unknown name
((14 + 2.5) / 3)
  14 + 2.5 -> 16.5
  16.5 / 3 -> 5.5
= 5.5
history, newest first:
  $4 = 35
  $3 = 11.5
  $2 = 2.5
  $1 = 14
```

## What a module exports

Everything at the top level of a module is visible to whoever imports it, unless a scope directive says otherwise. `#scope_module` limits what follows it, in that file, to the module's own files, and the other three files all begin with it:

```jai fragment program=../examples/modules/calc/modules/Calc/evaluate.jai
#scope_module

Function :: Named(Builtin);
```

That leaves a short public surface, the declarations in `module.jai`: `calculate`, the `Variable` type a caller needs in order to build the list of names, `Named` and `Builtin`, the types that it and the list of built-in functions are made of, and the `calc_trace` member of the context. A program that reaches for the tokenizer is told there's no such thing:

```jai fragment program=../examples/modules/calc/private.jai
main :: () {
    tokens := tokenize("1 + 2");
    print("%\n", tokens);
}
```

```console cwd=../examples/modules/calc fails
$ jacket run private.jai
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  front end                 21 ms  100%
× failed in front end after 0.82 s  1 error

error[unknown-identifier]: unknown identifier `tokenize`
   ╭─[private.jai:5:15]
 4 │ main :: () {
 5 │     tokens := tokenize("1 + 2");
   ·               ━━━━━━━━ not found in this scope
 6 │     print("%\n", tokens);
   ╰─
```

The two other directives are `#scope_file`, which limits a declaration to its own file and is good for helpers that shouldn't collide with names elsewhere, and `#scope_export`, which switches back to exporting.

## Module parameters

A module can let whoever imports it choose some of its constants. `Calc` declares one, with a default, and `calculate` tests it with `#if`, so that the printing code only exists when it was asked for:

```jai fragment program=../examples/modules/calc/modules/Calc/module.jai
    #if SHOW_TOKENS {
        for tokens print("% `%`\n", it.kind, it.text);
    }
```

The importer passes a value in parentheses after the name:

```jai fragment program=../examples/modules/calc/tokens.jai
#import "Basic";
#import "Calc"(SHOW_TOKENS = true);

main :: () {
    result, _ := calculate("2 * (width + 1)", .[.{ "width", 4 }], .[]);
    print("= %\n", result);
}
```

```console cwd=../examples/modules/calc
$ jacket run tokens.jai
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  front end                 23 ms   30%
  prepare output           3.7 ms    5%
  codegen                   16 ms   21%  direct · 10 threads
  link                      34 ms   44%  ld 27106.1 (Apple)
  output                 target/out/host/debug/tokens
✓ built debug [unoptimized] in 0.08 s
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

Because a parameter is a constant inside the module, it can size an array or pick which file to load, which a variable set at run time couldn't do.

## Less common forms

A file can name the module or program it's part of with `#this`, which is occasionally useful for writing a declaration's full name:

```jai
#import "Basic";

This_File :: #this;

answer :: 42;

main :: () {
    print("%\n", This_File.answer);
}
```

### Parentheses around the string

> [!SPECULATIVE]

`#import` and `#load` also accept their string in parentheses, as in `#import("Math");`, with the same meaning.

### Importing into a struct

> [!SPECULATIVE]

A struct can hold a named import like any other constant, and `using` it there makes the names available to the struct's own procedures. `,only` picks which ones:

```jai
#import "Basic";

Vector :: struct {
    x, y: float;

    M :: #import "Math";
    using,only(sqrt) M;

    length :: (v: Vector) -> float {
        return sqrt(v.x * v.x + v.y * v.y);
    }
}

main :: () {
    print("%\n", Vector.length(.{ 6, 8 }));
}
```

The reference page on [imports](../spec/modules/imports.md) has the full lookup order.
