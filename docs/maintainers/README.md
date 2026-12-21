# Maintainer documentation

How the compiler, the standard library and the tools are built, tested and released. The pages for people using Jacket start at the [documentation index](../README.md). Everything else about how a part works is in the module doc comments of its crate or the docstring of its tool.

## Compiler and native back ends

- [Architecture and crates](compiler/architecture.md): where each part lives and how a compile flows through them.
- The front end, interpreter, IR, language server, module cache, targets and the native back ends are described in the module docs of `crates/jaic`, `crates/jaic-syntax`, `crates/jai-language-server`, `crates/jaic-llvm`, `crates/jaic-cranelift`, `crates/jaic-tpde`, `crates/jaic-direct` and `crates/jaic-native`.
- [Targets](../targets/README.md), [embedded and freestanding targets](../targets/embedded.md) and [debug information](../targets/debug-info.md) are user pages.

## Standard library

- [Writing stdlib doc comments](stdlib/doc-comments.md) and [API guidelines for Extensions](stdlib/api-guidelines.md).
- [Extensions](../extensions/README.md) and [Postgres](../postgres/README.md).
- [C library bindings](tools/native-bindings.md) and [header comment styles](../tools/bindings-comments.md).

## Building and testing

- [Development](tools/development.md): the build slot, hooks, dependency policy and CI.
- [Testing](tools/testing.md), [benchmarks and profiling](tools/benchmarks.md), [LLVM setup](tools/llvm-setup.md).
- [Upstream corpus](tools/upstream-corpus.md) and [releases](tools/releases.md).
- Every script under `tools/` explains itself in its docstring; `tools/README.md` lists them.
- The README's terminal images are made from [these commands](../assets/readme/screens.md).
