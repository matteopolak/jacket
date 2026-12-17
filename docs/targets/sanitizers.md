# Sanitizers for native builds

`jaic -sanitize address,undefined` instruments a native build with AddressSanitizer and the UBSan checks that exist at the LLVM IR level, and links the matching runtime. It catches native-codegen bugs that happen to run fine (wrong layout, ABI marshalling that writes past a temporary, slots that are too small) and ordinary memory errors.

```
$ jacket run uaf.jai -sanitize address
==58208==ERROR: AddressSanitizer: heap-use-after-free on address 0x603000001010 ...
    #5 0x000102bff350 in main.7 uaf.jai:7
```

## Flags and environment variables

`-sanitize address|undefined|fuzzer` or a comma list. `JAIC_LINKER`, `LLVM_PREFIX`, `ASAN_OPTIONS`, `UBSAN_OPTIONS`. Sweep: `--sanitize`, `--native`, `--opt`, `--jobs` (ASan roughly doubles memory; keep jobs low on small machines).

## Requirements

LLVM's `asan` and `bounds-checking` passes through `inkwell`, and compiler-rt runtimes of the same LLVM. CI runs the sweep under ASan and UBSan on Linux and macOS at `-O0` and `-O2` (`.github/workflows/ci.yml`).
