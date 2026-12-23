# Metaprogram extensions

How `jaic` starts a build, runs plugins and debugs compile-time code.

Extends [The metaprogram](../compile-time/metaprogram.md), [Compilation model and the default metaprogram](../compile-time/compilation-model.md) and [Plugins and test runners](../compile-time/plugins.md).

## No default metaprogram

`jaic` reads the command-line options itself and compiles a source file with no metaprogram in between. A build file is compiled like any other source file, and `+Name` adds a plugin to the build. The `Default_Metaprogram` module holds a metaprogram, run by its `build` procedure, that compiles a program from command-line options and plugins.

## Tests

[`jacket test`](../../tools/jacket-test.md) runs tests; `jaic` builds no test framework into a program.

## Debugging

`jaic -debug_compile_time` serves a debugger for `#run` code and metaprograms. See [Debugging compile-time code](../../tools/debugging-compile-time-code.md).
