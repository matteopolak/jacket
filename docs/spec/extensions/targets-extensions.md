# Target extensions

Targets named by LLVM triple, and 32-bit WebAssembly.

Extends [Targets and platforms](../modules/targets.md).

## Target triples

A 32-bit or big-endian target is named by its LLVM triple with `-target`, as in `-target i686-unknown-linux-gnu`.

## 32-bit WebAssembly

`jaic` also builds a 32-bit module, named by its triple, such as `-target wasm32-wasi`. See [WebAssembly](../../targets/wasm-target.md).
