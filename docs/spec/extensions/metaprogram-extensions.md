# Metaprogram extensions

How `jaic` starts a build, runs plugins, treats unknown `#compiler` procedures and debugs compile-time code.

Extends [The metaprogram](../compile-time/metaprogram.md), [Compilation model and the default metaprogram](../compile-time/compilation-model.md), [Compile-time procedures](../compile-time/compile-time-procedures.md), [Code values](../macros/code-values.md) and [Plugins and test runners](../compile-time/plugins.md).

## No default metaprogram

`jaic` reads the command-line options itself and compiles a source file with no metaprogram in between. A build file is compiled like any other source file, and `+Name` adds a plugin to the build. The `Default_Metaprogram` module holds a metaprogram, run by its `build` procedure, that compiles a program from command-line options and plugins.

## Empty code and blocks

`#code,null` is the empty code, and a `Code` variable that was never set holds it too. As a condition it is false, at run time and in `#if`; `#code null`, which holds the expression `null`, is true.

A `#code { ... }` block has the type `void`, so a macro that returns `body.type` takes blocks and expressions alike. A macro's result type may also use the member inside a larger type, such as `*body.type` or `[] body.type`.

## Compiler procedures

`jaic` accepts a declaration of a `#compiler` procedure that it does not provide. Running it at compile time is an error, `unsupported compiler operation`.

## Tests

[`jacket test`](../../tools/jacket-test.md) runs tests; `jaic` builds no test framework into a program.

## Debugging

`jaic -debug_compile_time` serves a debugger for `#run` code and metaprograms. See [Debugging compile-time code](../../tools/debugging-compile-time-code.md).
