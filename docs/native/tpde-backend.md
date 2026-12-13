# TPDE backend

`-backend tpde` has [TPDE](https://github.com/tpde2/tpde) write the machine code of an unoptimized Linux build. jaic lowers the program to LLVM IR as for the [LLVM backend](llvm-backend.md), and TPDE compiles each module to an ELF object in one pass, in place of LLVM's code generator. Linking is the same as for LLVM.

```sh
cargo build --release -p jaic-cli --features tpde
jaic main.jai -backend tpde
```

What to expect:

- **Faster code generation.** TPDE's codegen phase takes under half of LLVM's `-O0` time, and its programs run a little faster than LLVM's `-O0` ones ([speed](#speed)).
- **Line tables, no variables.** With debug information on (the `-O0` default), the build has line tables and one `DW_TAG_subprogram` per procedure, so gdb and lldb break by `file:line`, step and show backtraces. Variables, lexical blocks and types are not described.
- **Never a default, never a fallback.** TPDE writes a build only when `-backend tpde` (or `Build_Backend.TPDE`) asks for it. A build it cannot write fails, naming TPDE and the target; it is not handed to LLVM or Cranelift.

## Getting it

**Release builds on Linux (x86-64 and arm64) include TPDE**: `jaic -backend tpde` works in those archives, the Homebrew formula and `install.sh` on Linux. macOS and Windows archives do not have it, since TPDE writes ELF only.

From source, TPDE is C++ built by `crates/tpde-sys`, so it is not in the default build:

- `jaic-cli --features tpde` builds it into `jaic`. With `lazy-llvm`, build `jaic-backend --features tpde` instead.
- The build needs `cmake` and the `clang` and `clang++` of the LLVM jaic links (`llvm-config --bindir`). TPDE's encoders are generated from C templates compiled to LLVM bitcode, and that clang must read and write the same LLVM version as the library.
- Without the feature, `-backend tpde` fails with `this jaic was built without TPDE`.
- Release archives get it from `build_pgo.py --tpde` (`jaic-backend --features static,tpde`); the release job installs cmake and uses the clang of the LLVM release it links ([releases](../tools/releases.md#how-a-release-is-built)).

`tpde-sys/vendor/` holds the parts of TPDE and its submodules (fadec, disarm, spdlog) that the build uses, at the commits in `vendor/SOURCE.txt`. `tools/native/vendor_tpde.py` refreshes it and applies `tpde-sys/patches/`. `tpde-sys/CMakeLists.txt` builds only the LLVM front end and the x86-64 and AArch64 compilers, without exceptions; `src/shim.cpp` is the C entry point (`jaic_tpde_compile`), which also turns TPDE's log messages into the error text.

## How objects are written

`emit_module` in `crates/jaic-llvm/src/emit.rs` checks the build (`tpde::check`), lowers each codegen unit as usual and passes the finished module to `tpde::write` instead of `TargetMachine::write_to_file`. Codegen units are compiled in parallel as for LLVM. The lowering differs in a few places (`ObjectWriter::Tpde` in `LowerOptions`):

- **Debug information** is locations only: a `DISubprogram` per function and a `DILocation` per `Loc`, without variables, globals or types (`DebugInfo::lines_only`). `tpde-sys/patches/0002-record-code-and-add-sections.patch` has TPDE-LLVM record where the code of each location starts and each function's size, and lets the caller add sections before the object is built. `tpde::write` turns those offsets into line tables and procedures with `jaic-dwarf` (`jaic_tpde::debug::sections`, shared with [`-backend tpde-direct`](tpde-direct.md)), each line in its procedure's own file as LLVM's debug information has it, and the C entry point adds them to the object.
- **Results.** TPDE returns only what the C convention returns in registers (x86-64: two integers and two floats; AArch64: eight of each). A Jai procedure with more results, or with `float80` or `float128` results among several, returns them through a hidden pointer to a struct (`RetPlan::Memory`), as it returns aggregates.
- **Inline assembly.** TPDE compiles only the inline assembly forms of Clang's `cpuid.h`, so `cpuid` and `xgetbv` are written in those forms. Module assembly (`#asm` at module level, `@Module_Asm`) and the fiber routines are not put in the modules: LLVM assembles them into one more object, `<output>.asm.o`, and the fiber routines are global and hidden so the modules can call them (`jaic::fiber::object_asm`).

## What it does not do

- targets other than x86-64 and arm64 Linux: TPDE writes ELF only
- optimized builds (`-o`, `-od`, `-O1` and above), sanitizers, coverage, `-cpu` and target features, `machine_code_optimization_setting`, `-dev_o0_passes`
- variables, lexical blocks and types in debug information
- `#asm` string compares (`pcmpistri` and its kin), which lower to vectors of booleans TPDE does not compile; the other `#asm` instructions work
- module assembly in a single-object build (`emit_object`, as a metaprogram's `-codegen_units 1` build uses): it needs an object of its own

A refused option, target or string compare is reported before anything is lowered (`tpde::check`, `tpde::check_program`):

```text
error[cli-failure]: TPDE does not support this target: it writes ELF objects for x86-64 and arm64 Linux only (target aarch64-apple-darwin)
```

A construct TPDE cannot compile is reported with TPDE's own message after `TPDE could not compile this build:`.

## Speed

`bench compile --backends llvm,cranelift,tpde --flags=-no_debug_info --modes build --count-instructions` on Linux x86-64 (Intel i7-6700K, 4 cores, 8 threads), median of 7 runs, every build without debug information so the three write the same thing. "Codegen" is the `-timings` codegen bucket, which includes preparing the IR all three share; "lines" counts the workload's own code, not the modules it imports. Corpus projects ran in the benchmark sandbox.

| Workload | Lines | Codegen s LLVM / Cranelift / TPDE | Build s LLVM / Cranelift / TPDE | Compiler instructions (M) LLVM / Cranelift / TPDE | Program run s LLVM / Cranelift / TPDE |
| --- | ---: | --- | --- | --- | --- |
| `hello` | 4 | 0.028 / 0.021 / 0.012 | 0.144 / 0.139 / 0.128 | 1344 / 1189 / 1065 | |
| `stdlib-imports` | 26 | 0.031 / 0.026 / 0.014 | 0.164 / 0.159 / 0.143 | 1585 / 1353 / 1208 | |
| `gen-10k` | 9,504 | 0.068 / 0.050 / 0.030 | 0.235 / 0.220 / 0.204 | 2741 / 2131 / 1707 | |
| `gen-60k` | 57,011 | 0.241 / 0.159 / 0.103 | 0.601 / 0.535 / 0.454 | 8331 / 6173 / 4163 | |
| `gen-300k` | 284,913 | 1.088 / 0.713 / 0.464 | 2.379 / 2.098 / 1.742 | 35092 / 25991 / 15986 | |
| `jails` (corpus) | 10,476 | 0.117 / 0.118 / 0.055 | 0.357 / 0.357 / 0.291 | 4326 / 4329 / 2380 | |
| `jaison-run` (corpus) | 1,733 | 0.050 / 0.033 / 0.023 | 0.195 / 0.174 / 0.164 | 1913 / 1558 / 1336 | 3.67 / 4.99 / 3.26 |
| `jai-xml-run` (corpus) | 1,404 | 0.034 / 0.028 / 0.017 | 0.169 / 0.164 / 0.154 | 1681 / 1416 / 1235 | 3.69 / 4.61 / 3.19 |
| `matrix` | 25 | 0.029 / 0.020 / 0.012 | 0.143 / 0.138 / 0.128 | 1356 / 1196 / 1069 | 0.54 / 0.86 / 0.36 |
| `nbody` | 31 | 0.028 / 0.021 / 0.012 | 0.143 / 0.138 / 0.128 | 1351 / 1191 / 1067 | 0.123 / 0.143 / 0.102 |

- TPDE's codegen takes 0.41 to 0.50 of LLVM's `-O0` time and 0.47 to 0.70 of Cranelift's; it compiles 2.4 to 5.3 million IR instructions a second, LLVM 1.0 to 2.3 and Cranelift 1.3 to 3.5.
- The build takes 0.73 to 0.91 of LLVM's time. The front end and link are the same, so small programs gain least: on `gen-300k` the front end is 1.04 s of TPDE's 1.74 s build.
- Its programs run in 0.67 to 0.89 of the time of LLVM's `-O0` programs, and executables are the same size.
- With debug information on, as `-O0` builds are by default, LLVM and Cranelift spend more: TPDE's codegen is then 0.29 to 0.40 of LLVM's and the build 0.60 to 0.83, measured before TPDE builds had line tables. On a 4-core cloud machine, line tables add about a tenth to TPDE's codegen on `gen-60k` (0.076 to 0.086 s) and 13% to its executable, which stays 21% smaller than LLVM's, whose debug information also describes variables and types.
- On one thread (`-threads 1`), TPDE's codegen is 0.27 to 0.29 of LLVM's, and 0.19 to 0.20 with debug information.
- `jails` is written by LLVM under `-backend cranelift` (a fallback), so the two match there.

### Where the codegen time goes

`-timings` splits codegen into stages ([jaic CLI](../tools/cli.md)). On one thread without debug information, the CPU seconds per stage:

| Workload | Building LLVM IR, LLVM / TPDE | Writing the object, LLVM / Cranelift / TPDE | Rest of the unit, LLVM / TPDE |
| --- | --- | --- | --- |
| `hello` | 0.011 / 0.011 | 0.049 / 0.024 / 0.005 | 0.001 / 0.001 |
| `gen-10k` | 0.037 / 0.037 | 0.178 / 0.088 / 0.016 | 0.002 / 0.002 |
| `gen-60k` | 0.128 / 0.129 | 0.746 / 0.378 / 0.065 | 0.043 / 0.038 |
| `gen-300k` | 0.602 / 0.599 | 3.508 / 1.820 / 0.302 | 0.236 / 0.210 |
| `jails` (corpus) | 0.071 / 0.072 | 0.338 / 0.337 / 0.031 | 0.003 / 0.003 |

- TPDE turns LLVM IR into an object 10 to 12 times faster than LLVM's code generator, and 14 to 17 times faster with debug information on (before TPDE builds had line tables).
- Building the LLVM module costs both writers the same, so it is now TPDE's largest stage: on `gen-300k`, 0.60 s of its 1.25 s codegen, against 0.30 s for TPDE itself and 0.21 s for creating and dropping modules. In parallel, building the modules takes 1.5 s of CPU against TPDE's 0.53 s.
- Cranelift builds its own IR in 0.37 s of CPU on `gen-300k` and compiles it in 1.82 s.
- [TPDE from jaic IR](tpde-direct.md) is a design for skipping the LLVM module: TPDE reading jaic's IR through an adaptor of its own.

## Changing the backend

- A new IR instruction or intrinsic that TPDE cannot compile in the form LLVM takes: lower it under `self.writer == ObjectWriter::Tpde` in a form it can, as for `cpuid`. Only when there is none, refuse it in `tpde::check_program`.
- A new option that changes code generation: refuse it in `tpde::check` with the option's name.
- Test on Linux with `cargo nextest run -p jaic-cli --features tpde --test native tpde`. Those tests run the corpus, the compiler regressions, the C ABI fixtures, the fibers and the examples with TPDE. `tpde_refuses_what_it_cannot_build` runs on every host. `cargo nextest run -p jaic-cli --features tpde --test debug_info tpde` checks the line tables with `llvm-dwarfdump --verify` and gdb. CI's `tpde` job builds jaic with TPDE and runs them on Linux x64 (and arm64 in the full tier) when `crates/tpde-sys`, `jaic-llvm`, `jaic-native`, `jaic-backend` or `jaic-cli` change ([job selection](../tools/ci-job-selection.md)).

## Crates it uses

- TPDE (Apache-2.0 WITH LLVM-exception), with fadec (BSD-3-Clause), disarm (BSD-3-Clause) and spdlog (MIT), vendored in `crates/tpde-sys`.
- `jaic-llvm` (lowering, the module asm object) and `llvm-sys`, for the LLVM it links.
