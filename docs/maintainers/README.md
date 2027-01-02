# Maintainer documentation

How to change the compiler, the standard library and the tools. Pages for people using jacket start at the [documentation index](../README.md).

## Start here

- [Build from source](../building.md): from a new machine to a built compiler.
- [Development](tools/development.md): commands, git hooks, dependencies, toolchains and CI.
- [Testing](tools/testing.md): which tests to run and how to add one.

## How it works

- [Architecture and crates](compiler/architecture.md): where each part lives and how a compile flows through them.
- [Splitting checking from lowering](compiler/typed-lowering-plan.md): a proposal, with a trial for binary operators.
- The module docs of `crates/jaic`, `crates/jaic-syntax`, `crates/jai-language-server`, `crates/jaic-llvm`, `crates/jaic-direct` and `crates/jaic-native` describe the front end, the interpreter, the language server and the native back ends.
- Each script under `tools/` describes itself in its docstring; `tools/README.md` lists them.

## Standard library

- [Writing doc comments](stdlib/doc-comments.md) and [API guidelines for Extensions](stdlib/api-guidelines.md).
- [C library bindings](tools/native-bindings.md) and [header comment styles](../tools/bindings-comments.md).

## Other tasks

- [Benchmarks and profiling](tools/benchmarks.md).
- [Upstream corpus](tools/upstream-corpus.md): real Jai projects the compiler is checked against.
- [Releases](tools/releases.md).
- [The README's terminal images](../assets/readme/screens.md).
