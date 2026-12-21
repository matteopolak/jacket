//! `-backend direct`: jaic IR to machine code in one pass, with no code generator library.
//!
//! What exists is in `crates/jaic-direct/src/lib.rs`. A function is lowered by
//! [`func::lower::lower_func`] through a [`func::lower::TargetLower`] (`x64`, `a64`) written
//! once over the emitter traits of `jaic-asm`, so the same lowering produces assembly text (for
//! tests) and machine code.
//!
//! x86-64 System V and arm64 have a lowering so far, only through the text emitters: see
//! [`emit_text`]. [`emit_objects`] refuses what the lowering refuses, then names the missing
//! object writer.
//!
//! `-backend direct` is a code generator written here: jaic IR to machine code in one pass, with no
//! code generator library. This page says what is in the tree, how the
//! pieces fit, how each part is tested and who owns which file.
//!
//! Status: Phases 0 to 2 are landed for the targets listed in Targets. `emit_objects`
//! compiles x86-64 and arm64 (Linux, macOS, Windows, Android where a section below says so) and wasm
//! through the binary encoders and the object writers, with unwind tables and debug information, and
//! the suites below pass with the same pass and fail sets as Cranelift (LLVM for wasm). The optimizer,
//! the switch of the default and a few refusals (see Refusals) are not done.
//!
//! `-backend direct` is by name only. It is never the default and never the fallback of another
//! backend. A build it cannot write fails and names the first thing it refuses:
//!
//! ```text
//! error[cli-failure]: direct does not support Store (null-pointer checks are not emitted yet), in 'runtime_entry'
//! ```
//! ## The crates
//!
//! | Crate | What it holds |
//! | --- | --- |
//! | `jaic-object` | `ObjectSink`, the symbol, section and relocation types, the ELF, Mach-O, COFF and wasm writers (`create`), the unwind-table writers (`unwind_writer`, from one `FrameDesc` per function), and `text::AsmSink`, which writes assembly text for tests. |
//! | `jaic-asm` | `CodeBuf` (bytes, labels, patching), the `Code` supertrait, the `x64::Emit` and `a64::Emit` traits with their operand types, the binary encoders `x64::Asm` and `a64::Asm`, and `Text` for both. |
//! | `jaic-codeview` | `CodeView` records from the same function descriptions DWARF uses. |
//! | `jaic-direct` | `check` (what is refused, found before anything is released), `units` (tasks, one arena per task), `symbols`, `data`, `reg`, `func/*` (analysis, frame, the two allocators, calls, the lowering loop), `abi/*` (System V, Microsoft x64, AAPCS64 with its Apple and Windows variants, wasm), `x64/`, `a64/` and `wasm/` (the lowerings), `debug/` (the DWARF and `CodeView` writers). |
//!
//! Lowering is generic over the emitter, so the same code writes text (tests) and bytes (product).
//! Lowering and encoding run in parallel over runs of functions (`units`), and the object is the same
//! whatever the number of threads.
//!
//! ## Targets
//!
//! x86-64 and arm64: Linux (System V, AAPCS64), macOS, Windows (Microsoft x64, arm64 Windows), x86-64
//! Android. wasm32 and wasm64 (WASI) through the wasm writer. Baseline CPU only: SSE2 scalar code on
//! x86-64 (the SSE4.2 string compare is written with baseline instructions), NEON where arm64 needs
//! it, no SIMD on wasm; `-cpu` and target features are refused, and `#target_features` only gates the
//! SHA instructions. Everything that runs here is run: x86-64 natively, arm64 under `qemu-aarch64`,
//! wasm under Node 24; Windows and macOS objects are read back with LLVM's tools and
//! handed over to a real machine.
//!
//! ## The allocator
//!
//! `func/alloc.rs` (`Greedy`) is greedy and block-local: a value used in another block is stored to its
//! home at its definition, everything else lives in registers within its block, and constants, slot
//! and symbol addresses, constant offsets and a compare whose only use is its branch are absorbed by
//! their uses. Only caller-saved registers are allocated, so no function saves a callee-saved register
//! and every prologue is the same. The moves it asks a target for (`Moves`) may come between the
//! target's own instructions, so they never touch the target's scratch registers. The reference
//! allocator (`func/reference.rs`) keeps every value in an 8-byte home and loads it for each use; it is
//! slow on purpose and stays as the second opinion (`emit_text_with`, `Via::TextAsmReference`).
//!
//! A register handed to an instruction is held until the instruction ends, so a call holds its
//! argument registers. On arm64 everything else a call passes goes through scratch registers
//! (`copy_source`, `piece_source`: copies and aggregate pieces), so any number of arguments fits. On
//! x86-64 an aggregate passed in pieces still holds a register for its address.
//!
//! ## How a part is tested
//!
//! - **Encoders and writers** are checked against another tool: assemble the same instructions with
//!   the C driver's assembler or read the object back with the `object` crate, as
//!   `crates/jaic-object/tests/asm_sink.rs` does for `AsmSink`.
//! - **Lowering** is tested with hand-built `ir::Program`s through
//!   `test_support::direct::same_as_interp(Input::Program(p), target, Via::TextAsm)`: the program
//!   is built with `ir::Builder`, its entry function is exported as `jaic_main`, and the native result
//!   is compared with the interpreter's. `crates/jaic-direct/tests/slice.rs` has the pattern.
//! - **The allocator** is tested on hand-built and random functions with a recording `Moves` whose
//!   record a checker executes symbolically (`crates/jaic-direct/tests/allocator.rs`, the
//!   `direct_alloc` fuzz target), and both allocators run the x86-64 and arm64 lowering tests against
//!   the interpreter. `crates/jaic-direct/tests/codegen_cost.rs` is a synthetic program for measuring
//!   code generation with callgrind.
//! - **Targets this host cannot run** use `test_support::direct::build` and read-back checks; their run
//!   tests are the same functions on a host that can. A missing tool is an `Err` with the install
//!   command, never a skip. Runners: native; arm64 Linux from an x86-64 Linux host through `qemu-aarch64 -L /usr/aarch64-linux-gnu`, linked with `aarch64-linux-gnu-gcc` (Debian: `qemu-user gcc-aarch64-linux-gnu libc6-dev-arm64-cross`; a missing piece is an error with that hint, never a fall back); `tools/wasi_run.ts` (Node 24) for wasm. A test that runs x86-64 or arm64 Linux output is ignored on a host that cannot run it (`cfg_attr(..., ignore = "...")`, shown as skipped; `--run-ignored all` forces it, and `run` then says which host it needs). LLVM tools (`clang`, `wasm-ld`) are found the way `jaic` finds them, and a missing one is an error with the install command, and assembly text is assembled with an explicit `--target`.
//! - `Via::Objects` is the product path (binary encoders and object writers); `same_as_interp` runs a
//!   hand-built program through the text path and through it. Whole Jai programs run through
//!   `crates/jaic-direct/tests/{x64,a64,wasm}_programs.rs` (a sample, and an ignored test over every
//!   corpus, regression and semantics program) against Cranelift's build (LLVM's for wasm), and
//!   `tools/differential/jaic_diff.py --backends native,native-direct` compares outputs.
//!
//! Every refusal test names the construct: `direct does not support Bin(Mul), in 'main'`.
//!
//! ## x86-64 targets
//!
//! x86-64 is compiled for Linux, Android, macOS and Windows (MSVC). What they need beyond the System
//! V or Microsoft convention:
//!
//! - **Android** is Linux's code: ELF, calls through the PLT, `Runtime_Support` for 128-bit
//!   division and float conversions (the NDK's runtime routines are not used, as with LLVM). Its C
//!   `long double` is binary128, classed SSE and SSEUP (psABI 3.2.3): one by value, alone or as a
//!   struct's only member, travels in one `xmm` register each way, as Clang passes it.
//!   `corpus_runs_natively_for_android_with_direct` and `c_long_double_on_x86_64_android` (ignored:
//!   they need the NDK, `ANDROID_NDK_HOME`) link statically against bionic and run on Linux.
//! - **macOS** objects record the deployment target LLVM's do (`MACOSX_DEPLOYMENT_TARGET`, else
//!   11.0); calls are `X86_64_RELOC_BRANCH`, so they reach a dylib's functions through stubs.
//! - **Windows** has no `__divti3` family: sema calls `Runtime_Support`'s soft procedures for
//!   128-bit division, remainder and float conversions there (`jaic::sema::wide`), so the lowering
//!   only meets the intrinsic in a build without `Runtime_Support`, and refuses it by name.
//! - **`@Module_Asm`** text has no assembler in `direct`: `jaic` assembles it with LLVM's, the one
//!   `-backend llvm` parses it with, into an object of its own beside direct's
//!   (`module_assembly_links_beside_the_direct_objects`).
//! - 32-bit x86 and other CPUs have no lowering and are refused by name. A freestanding x86-64
//!   target does not exist in jaic (only aarch64, Cortex-M and AVR are freestanding).
//!
//! ## Windows and macOS objects
//!
//! Neither runs on a Linux host, so `crates/jaic-cli/tests/native/direct_foreign_objects.rs` reads
//! them back: every corpus program is built for `x86_64-pc-windows-msvc` and `x86_64-apple-darwin`
//! through the binary path and through assembly text that clang's assembler (llvm-mc) turns into an
//! object. llvm-objdump decodes every instruction and the instruction streams must be equal
//! (branch targets and rip displacements aside: llvm-mc relaxes branches); the relocations against
//! undefined symbols must be llvm-mc's, and every relocation kind one the linker takes; the Windows
//! object links with `lld-link` against an import library made from its undefined symbols, with a
//! thunk per imported function and, for every function, unwind codes that are its prologue as
//! llvm-objdump decodes it; the macOS object links with `ld64.lld`, and every function's compact
//! unwind entry is an `rbp` frame over a `push rbp; mov rbp, rsp` prologue.
//!
//! On a real machine, one command runs what cannot run here:
//!
//! ```sh
//! python3 `tools/dev/direct_handover.py`
//! ```
//! On a Mac it runs `macho_links`, on Windows `coff_links` (with the ignored tests). Then it builds
//! every corpus program the interpreter passes with `-backend direct`, runs it and compares it with
//! the manifest: on a Mac for `aarch64-apple-darwin` (Apple silicon) and `x86_64-apple-darwin` (under
//! Rosetta 2 there: `softwareupdate --install-rosetta`), on Windows for `x86_64-pc-windows-msvc`
//! (emulated on arm64). It prints a line per step and a pass/fail summary, and exits 1 when
//! something failed. Windows can keep a program's file open for a moment after the program exits
//! (on arm64 the x86-64 emulator's cache service reads it; an antivirus scan does the same), so the
//! programs' folder is removed with retries for about 30 seconds, each retry printed as a `NOTE`;
//! a folder still in use after that is left, with a `WARNING` naming it.
//!
//! jaic is built the way CI builds it on that OS. On Windows that is
//! `--no-default-features --features static-llvm` for the host's MSVC target, with
//! `-C target-feature=+crt-static` added to `CARGO_TARGET_<TRIPLE>_RUSTFLAGS` (or to `RUSTFLAGS`
//! when that is set): the official LLVM release is built against the static C runtime, and jaic's
//! default features fail to link against it (`.github/actions/setup-windows`). On macOS it uses the
//! default features. `--llvm dynamic` or `--llvm static` overrides the choice, for example for an
//! LLVM built with the dynamic C runtime.
//!
//! ## Part table
//!
//! Each file below is owned by exactly one part. A part edits only its own files; a change another
//! file needs is made by whoever owns that file (Phase 0 files: Phase 2).
//!
//! | Part | Owns |
//! | --- | --- |
//! | A1 x86-64 encoder | `jaic-asm/src/x64/asm.rs`, `jaic-asm/tests/x64*`, `tools/generators/asm_fixtures.py` |
//! | A2 arm64 encoder | `jaic-asm/src/a64/asm.rs`, `jaic-asm/tests/a64*` |
//! | O1 ELF writer | `jaic-object/src/elf.rs`, `tests/elf*` |
//! | O2 Mach-O writer | `jaic-object/src/macho.rs`, `tests/macho*` |
//! | O3 COFF writer | `jaic-object/src/coff.rs`, `tests/coff*` |
//! | O4 wasm object writer | `jaic-object/src/wasm.rs`, `tests/wasm*` |
//! | U unwind tables | `jaic-object/src/unwind/{eh_frame,win_x64,win_a64,compact}.rs` |
//! | D1 DWARF writer | `jaic-direct/src/debug/dwarf.rs` |
//! | D2 `CodeView` | `crates/jaic-codeview/` (new), the `CodeView` `DebugWriter` |
//! | C1 System V | `jaic-direct/src/abi/sysv.rs` |
//! | C2 Microsoft x64 | `jaic-direct/src/abi/win64.rs` |
//! | C3 AAPCS64 | `jaic-direct/src/abi/aapcs64.rs` |
//! | C4 wasm convention | `jaic-direct/src/abi/wasm.rs` |
//! | R register allocator | `jaic-direct/src/func/alloc.rs`, `func/analysis.rs` (lazy kinds) |
//! | L1 x86-64 lowering | `jaic-direct/src/x64/` |
//! | L2 arm64 lowering | `jaic-direct/src/a64/` |
//! | W wasm lowering | `jaic-direct/src/wasm/` |
//!
//! `store_stack_arg`, `copy_bytes`, `load_piece` and `store_piece` are added to `TargetLower` by L1 and L2 with the conventions' stack and aggregate support; `func/calls.rs` is changed by whichever of C1 to L2 needs it first, and says so.
//!
//! Phase 0 files (changed in Phase 2, or by a part that needs an interface change and says so):
//! `jaic-object/src/{lib,text,unwind}.rs`, `jaic-asm/src/{lib,buf}.rs`, `jaic-asm/src/*/{mod,text}.rs`,
//! `jaic-direct/src/{lib,check,units,symbols,data,reg}.rs`,
//! `jaic-direct/src/func/{mod,cx,frame,lower,calls,reference}.rs`, `jaic-direct/src/debug/mod.rs`, `jaic-direct/src/abi/mod.rs`,
//! the harness `test-support/src/direct.rs`, and the CLI plumbing.
//!
//! ## The rest of the plumbing
//!
//! - `-backend direct` in `jaic-cli-args` and `jaic-cli`; `Backend::Direct` in `jacket-config`;
//!   `Build_Backend.DIRECT` in `stdlib/internal/build-settings/module.jai`, which
//!   `Extensions/Build_Profile` re-exports as `Settings.Build_Backend`.
//! - `--backend direct` in `tools/differential/jaic_sweep.py` and `direct` in `tools/bench`'s
//!   `--backends`. The wiki benchmark does not list it yet.
//!
//! ## Refusals
//!
//! A build `direct` cannot write fails before any object is written and names the construct
//! (`direct does not support ..., in 'name'`); each refusal below has a test that names it.
//!
//! - **x86-64:** 128-bit division, remainder and float conversions without `Runtime_Support` on an OS
//!   other than Linux or macOS; `@Module_Asm` when `jaic-direct` is used alone (the driver
//!   assembles it with LLVM's assembler); other CPUs.
//! - **arm64:** the x86-only instructions, by design: `cpuid`, `xgetbv`, `pause`, `rdtscp`, `rdrand`,
//!   `rdseed`, and `syscall` (whose Linux numbers differ on arm64). The message names the instruction
//!   and the target: `` direct does not support `cpuid`, an x86-64 instruction, on aarch64-linux
//!   (arm64), in 'main' ``. In `#asm` sema refuses them first, for every backend (`` `cpuid` is an
//!   x86-64 instruction and the target is aarch64-linux (arm64); no backend can compile it ``), except
//!   `syscall`, which reaches the lowering. Also Windows 128-bit division and conversions in
//!   hand-built IR (sema calls `Runtime_Support` for them there). `rdtsc` reads the virtual counter
//!   after an `isb`; the portable `Pause` is `yield`.
//! - **wasm:** fibers, the cycle counter (jaic's LLVM path refuses it too), the x86 machine intrinsics,
//!   128-bit division, remainder, product checks and float conversions in hand-built IR (the compiler
//!   writes them as Jai code on wasm), and `llvm.*` names outside the known set.
//! - **Everywhere:** `-cpu` and target features (baseline CPU only), and 32-bit targets.
//!
//! Where the reference compilers disagree with `direct` and the reference is the one at fault, the
//! disagreement is a named test with a minimal repro: binary128 `0 / 0` gives the Arm default NaN
//! under `direct` and Cranelift and a different NaN under LLVM's libgcc routine
//! (`quad_nan_of_zero_by_zero_is_the_arm_default_nan`); wasm64's assembler type-checks a 64-bit
//! `call_indirect` index against a 32-bit table (llvm/llvm-project#242985), so wasm64 text is assembled
//! with `-Wa,--no-type-check`.
//!
//! ## Measurements
//!
//! Release builds, x86-64 Linux, counted with callgrind (instructions, not time). The four code
//! generators are measured with the same `jaic` (built with `--features tpde`), each project built
//! single-threaded in the gate's sandbox by `tools/bench/backend_cost.py` (`--backends
//! direct,direct-nodebug,...` and `--run examples/raymarch,aoc2022-mimhufford`). The front end is the same
//! for all four, so the whole build understates how much the code generators differ.
//!
//! Whole build in compiler instructions, with debug information / without. `game2d` and `editor` need
//! system libraries the measuring machine lacks: everything before the link is counted. Most of
//! `raymarch`'s build comes before code generation: it changes little between code generators.
//!
//! | Workload | `direct` | Cranelift | LLVM `-O0` | TPDE |
//! | --- | ---: | ---: | ---: | ---: |
//! | `examples/game2d` | 2,292M / 2,208M | 4,749M / 4,554M | 8,651M / 6,760M | 2,497M / 2,444M |
//! | `examples/editor` | 2,562M / 2,467M | 5,476M / 5,252M | 9,947M / 7,805M | 2,798M / 2,738M |
//! | `examples/sitegen` | 557M / 543M | 1,111M / 1,072M | 1,898M / 1,525M | 609M / 602M |
//! | `examples/kvdb` | 756M / 735M | 1,539M / 1,481M | 2,696M / 2,153M | 828M / 814M |
//! | `aoc2022-mimhufford` | 480M / 468M | 1,097M / 1,054M | 1,949M / 1,533M | 534M / 530M |
//! | `aoc2022-15-rexim` | 290M / 293M | 570M / 560M | 987M / 801M | 318M / 323M |
//! | `aoc2023-02-rexim` | 277M / 281M | 538M / 529M | 925M / 754M | 302M / 308M |
//! | `jai-comparisons-multi` | 239M / 237M | 437M / 425M | 723M / 587M | 259M / 258M |
//! | `validate_files` | 276M / 280M | 534M / 526M | 918M / 748M | 301M / 307M |
//! | `examples/raymarch` | 2,620M / 2,623M | 2,836M / 2,828M | 3,154M / 3,014M | 2,643M / 2,645M |
//!
//! Against `direct` (geometric mean over the nine gate workloads, `raymarch` aside): Cranelift costs
//! 2.02x with debug information and 1.98x without, LLVM `-O0` 3.52x and 2.86x, TPDE 1.09x and 1.11x.
//!
//! `.text` of the linked programs (built with debug information). Cranelift's is 1.41x `direct`'s,
//! LLVM `-O0`'s 0.92x and TPDE's 1.00x:
//!
//! | Workload | `direct` | Cranelift | LLVM `-O0` | TPDE |
//! | --- | ---: | ---: | ---: | ---: |
//! | `examples/sitegen` | 451 KB | 658 KB | 423 KB | 464 KB |
//! | `examples/kvdb` | 664 KB | 911 KB | 587 KB | 635 KB |
//! | `aoc2022-mimhufford` | 480 KB | 688 KB | 446 KB | 486 KB |
//! | `aoc2022-15-rexim` | 223 KB | 316 KB | 205 KB | 225 KB |
//! | `aoc2023-02-rexim` | 207 KB | 294 KB | 191 KB | 209 KB |
//! | `jai-comparisons-multi` | 161 KB | 221 KB | 146 KB | 159 KB |
//! | `validate_files` | 206 KB | 292 KB | 189 KB | 207 KB |
//! | `examples/raymarch` | 168 KB | 233 KB | 152 KB | 166 KB |
//!
//! Instructions the built program executes (built with debug information, run once in the sandbox):
//!
//! | Program | `direct` | Cranelift | LLVM `-O0` | TPDE |
//! | --- | ---: | ---: | ---: | ---: |
//! | `examples/raymarch` | 21.1M | 31.4M | 18.8M | 25.1M |
//! | `aoc2022-mimhufford` | 50.77G | 64.60G | 47.40G | 56.46G |
//!
//! Code generation alone, per IR instruction:
//!
//! | What | `direct` | Cranelift |
//! | --- | ---: | ---: |
//! | No debug info (synthetic, x86-64 objects) | 818 | 8,755 |
//! | The same on arm64 | 994 | |
//!
//! The backend alone per IR instruction on the gate's workloads (`tools/bench/backend_cost.py`: the
//! code generator and object writing of `-backend direct`, divided by the IR instructions it gets),
//! with and without debug information:
//!
//! | Workload | With debug info | Without |
//! | --- | ---: | ---: |
//! | `examples/game2d` | 928 | 691 |
//! | `examples/editor` | 923 | 691 |
//! | `examples/sitegen` | 933 | 720 |
//! | `examples/kvdb` | 926 | 715 |
//! | `aoc2022-mimhufford` | 914 | 689 |
//! | `aoc2022-15-rexim` | 947 | 718 |
//! | `aoc2023-02-rexim` | 952 | 720 |
//! | `jai-comparisons-multi` | 938 | 718 |
//! | `validate_files` | 953 | 719 |
//!
//! Cranelift on the same workloads costs about 8,400 to 8,800 with debug information and 7,500 to
//! 7,900 without. The plan's target is 400; it is not met. Where the 914 of `aoc2022-mimhufford` go is
//! in the next section.
//!
//! ## Where the work stands
//!
//! Merged on this branch: every Phase 1 part (A1, A2, C1 to C4, D1, D2, L1, L2, O1 to O4, R, U, W, with W's
//! rounds 2 and 3), and the Phase 2 integration: the binary path for x86-64, arm64 and wasm, debug
//! information, the `direct` variants of the native and debug-information tests, whole-program tests
//! against Cranelift and LLVM, `native-direct` in `jaic_diff`, the `direct` CI job and the gate rows.
//!
//! Half-done or open:
//!
//! - Compile cost per IR instruction is about 690 to 720 without debug information and 915 to 955
//!   with it on the gate's workloads, against the plan's 400 (see Measurements and the next section).
//! - Windows and macOS objects are read back but never linked or run here: `macho_links`,
//!   `coff_links` (ignored) and the corpus run on real machines come from
//!   `tools/dev/direct_handover.py`.
//! - The unwind tables cover whole functions on ELF and Windows. Mach-O keeps compact unwind, which
//!   cannot describe epilogues; this matches the platform convention, as the system toolchain does the
//!   same. A frame compact unwind cannot describe at all is an error, not a DWARF-mode fallback. The
//!   `visualizers` and `CodeView` `direct` tests need Windows; the gate rows for `build-direct` were measured on a development container and may need
//!   `gate.py --update` on the CI runner.
//! - The refusals listed above remain.
//!
//! ## The suite with direct (`direct-default`)
//!
//! The `direct-default` CI job builds the suite with `-backend direct`, passed through each runner's
//! own options (`tools/ci/direct_default.py`); nothing changes jaic's default:
//!
//! | Part | How it takes direct |
//! | --- | --- |
//! | stdlib runtime tests, as native programs | `tools/stdlib/stdlib_runtime.py --backend direct` |
//! | Examples, corpus, compiler regressions | `tools/differential/jaic_sweep.py --native --backend direct` |
//! | The same programs against LLVM | `tools/differential/jaic_diff.py --backends native,native-direct` |
//! | The gate's workloads, in the `tools/bench` sandbox | `-backend direct` on each build |
//! | The whole `jaic-cli` test suite | `JACKET_TEST_BACKEND=direct`: every `jaic` a test starts gets `-unoptimized_backend direct`, so direct writes the unoptimized builds of tests that name no backend, and optimized builds stay with LLVM, as with direct as the default (`crates/test-support/src/lib.rs`) |
//! | arm64 Linux under qemu (Linux x64 only) | `jaic-direct`'s `a64_programs`, which name direct |
//!
//! A build direct cannot write fails naming the first function it declines
//! and, when there are more, `(N functions declined in all)`; the job's step summary counts the
//! declined functions over every part, by reason. A build direct refuses as a whole (an optimized
//! build, a target it has no lowering for) names no function; the summary counts the `jaic-cli` tests
//! that failed on one, by reason. Tests whose subject is another backend (LLVM IR, sanitizers,
//! coverage, the rows of the default build) name their own `-backend` or start `jaic` unflagged, so
//! they are not part of the count. It sets `continue-on-error`: it reports and never
//! blocks. Pull requests and pushes run Linux x64; nightly and manual runs add Linux arm64, macOS
//! arm64 and Windows x64 and arm64 (`direct_default_matrix` in `tools/ci/ci_changes.py`). Android needs
//! the NDK and is not part of it.
//!
//! First full run, Linux x64 in a development container (the other legs have not run yet):
//!
//! | Part | Result |
//! | --- | --- |
//! | stdlib runtime tests, native | 517 passed, 0 failed |
//! | Examples | 23 passed, 0 failed |
//! | Corpus | 54 passed, 0 failed |
//! | Compiler regressions | 854 passed, 0 failed |
//! | `jaic_diff`, corpus and regressions | 572 agree, 0 disagree (5 unsupported by both) |
//! | Gate workloads | all 9 compiled; `editor`'s link lacks `wgpu_native` on that machine |
//! | The whole `jaic-cli` suite | 700 of 754 passed, 54 failed |
//! | arm64 Linux under qemu | 6 of 6 passed |
//!
//! Functions direct declined over every part: 0. The 54 `jaic-cli` failures, by cause:
//!
//! | Cause | Tests |
//! | --- | ---: |
//! | The build is optimized (`-o`, `-O1` and above), which direct refuses | 48 |
//! | A target direct has no lowering for (arm64 freestanding, arm64 Android, i686 Linux) or a target CPU | 5 |
//! | A build that takes kept bodies (`-cache`) listed its functions in another order than the build that kept them, so their DWARF differed (`dwarf_of_a_build_that_takes_kept_bodies_is_the_dwarf_of_the_build_that_kept_them`); fixed since | 1 |
//!
//! The kept-bodies fault was direct's: it placed functions in the order the program numbered them,
//! which a warm build hands out differently. It now places them in the order of their symbolic keys
//! (`Program::func_keys`), as LLVM does, and `cache_order.rs` checks it.
//!
//! Since then `JACKET_TEST_BACKEND` names the code generator of unoptimized builds
//! (`-unoptimized_backend direct`), as direct as the default would: a test that asks for
//! optimization gets LLVM. Direct never falls back: a build for a target it has no lowering for (arm64
//! freestanding, arm64 Android, i686 Linux) or with a target CPU or features is refused. A test whose
//! subject is such a target starts `jaic` with `-backend llvm`, so the suite has no failure of that
//! kind; a build direct refuses as a whole that is not pinned is a failure the job's summary tallies
//! by reason.
//!
//! ## Next: a one-pass allocator over value lifetimes
//!
//! Where the 914 compiler instructions per IR instruction of `aoc2022-mimhufford` (with debug
//! information) go, from callgrind:
//!
//! | Part | Per IR instruction |
//! | --- | ---: |
//! | Lowering of instructions (`lower_inst`), of which loads and stores (`access`) are 94 | 249 |
//! | DWARF writer (`jaic-dwarf`) | about 170 |
//! | Object writing and the refusal scan (`emit_objects`) | 123 |
//! | Analysis (`func/analysis.rs`) | 99 |
//! | Allocator bookkeeping outside `lower_inst` (`use_reg`, `fill`, `end_inst`, `finish_inst`) | about 70 |
//! | Calls (`lower_call`) | 48 |
//! | Prologue, epilogue, terminators, parameters, variable homes | about 75 |
//! | The rest of the per-function loop | about 80 |
//!
//! Fast paths for single forms and cutting the layers between the lowering and the allocator were
//! tried and do not get there. `FuncCx`, `Active` and `Moves` are inlined away, so lowering a load
//! straight from allocator state saved about 5 per IR instruction. The rest is spread thin: loop
//! overhead, bounds checks, the allocator asking per use whether a value is in a register, in its
//! home or made again, and the encoders, none of them more than a few percent. Even halving every part
//! this backend owns leaves the DWARF writer and object writing at about 290.
//!
//! The design: compute value lifetimes once, then lower with every location already known.
//!
//! - One walk replaces Analysis and the per-instruction bookkeeping of `Greedy`. It finds each value's
//!   live range (definition, last use, whether it crosses a block), the lazy kinds as today, and the
//!   calls and clobbers it spans.
//! - A linear pass over the ranges, sorted by start (they mostly already are, since the walk visits
//!   definitions in order), gives each value one location for its whole life: a register, its home,
//!   or "made at each use" for constants and frame and symbol addresses. A value live across a call
//!   that clobbers its register gets a home (only caller-saved registers are allocated, as now); a
//!   value used in another block keeps the "stored at its definition" rule, so block boundaries need
//!   no moves.
//! - Allocator state is one array of 8-byte locations per value plus a free-register set per point
//!   during the pass. The lowering reads `loc(v)` instead of calling `use_reg` and `end_inst`;
//!   nothing is tracked per instruction.
//! - Fixed registers (call arguments, results, division) are constraints on the ranges that meet
//!   them: a range that would hold such a register at that point is given another one, or a move is
//!   planned at the use.
//! - The reference allocator stays as it is, behind the same `Allocator` interface, and is the one to compare against
//!   when the new one disagrees.
//! - Shared with the other backends: nothing new; the IR, `jaic::ir::NullChecks` (unused here) and the
//!   call plans stay as they are.
//!
//! Estimates, not measurements: the lifetime walk costs about what Analysis costs now (about 100) and
//! removes the bookkeeping (about 70) and most of the per-use questions inside `lower_inst` and
//! `access` (about 60 to 100). That is a saving of roughly 130 to 170 per IR instruction, so about
//! 745 to 785 with debug information. Reaching 400 also needs the DWARF writer and object writing
//! to drop by about half.
//!
//! Risks: values live across many calls get homes where `Greedy` kept them in registers between
//! calls, so the code is a little slower; constraints from fixed registers are where linear-scan
//! allocators usually go wrong; and the debug information reads variable homes from the allocator,
//! so `var_homes` must keep naming the same places.
//!
//! Test plan: `x64_programs`, `a64_programs` and `wasm_programs` with `--include-ignored`, the
//! `native` and `debug_info` tests for `direct`, `null_check_subset` (`every_program`), and
//! `jaic_diff` over `corpus` and `gen:1:150` with `native-direct`. The reference allocator lowers
//! every test program as well, and a program whose output differs between the two is a failure.
//! Cost is measured with `tools/bench/backend_cost.py` on all nine workloads, with and without debug
//! information.
//!
//! Order of work: (1) the lifetime walk beside Analysis, checked against it in debug builds; (2) the
//! location pass and `loc(v)`, with `Greedy` still the product; (3) x86-64 lowering on the new
//! locations, behind `Choice`, until every test passes, then made the default; (4) arm64; (5) remove
//! `Greedy` and the bookkeeping it needed.
use std::path::{Path, PathBuf};

use jaic::ir::{Capabilities, Program};
use jaic::target::{Target, TargetCpu, TargetOs};
use jaic_native::Options;

pub mod a64;
pub mod abi;
pub mod check;
pub mod data;
pub mod debug;
pub mod func;
pub mod reg;
pub mod symbols;
pub mod units;
pub mod wasm;
pub mod x64;

/// Why this backend wrote no object.
#[derive(Debug)]
pub enum Error {
    /// The build uses something this backend does not compile; another backend can build it.
    Unsupported {
        /// What, as in "does not support {what}".
        what: String,
        /// Where, as in "in 'main'".
        place: Option<String>,
    },
    /// Anything else: an I/O error, a missing object writer, or a fault in this backend.
    Failed(String),
}

impl Error {
    /// The error said to happen at `place`, unless it already names one.
    #[must_use]
    pub fn at(self, place: impl FnOnce() -> String) -> Error {
        match self {
            Error::Unsupported {
                what,
                place: None,
            } => Error::Unsupported {
                what,
                place: Some(place()),
            },
            Error::Failed(message) => Error::Failed(format!("{}: {message}", place())),
            other @ Error::Unsupported {
                ..
            } => other,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Unsupported {
                what,
                place: None,
            } => write!(f, "direct does not support {what}"),
            Error::Unsupported {
                what,
                place: Some(place),
            } => write!(f, "direct does not support {what}, {place}"),
            Error::Failed(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {
}

impl From<jaic_object::ObjectError> for Error {
    fn from(e: jaic_object::ObjectError) -> Error {
        Error::Failed(e.to_string())
    }
}

impl From<jaic_asm::AsmError> for Error {
    fn from(e: jaic_asm::AsmError) -> Error {
        Error::Failed(e.to_string())
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Failed(e.to_string())
    }
}

/// What the lowering compiles itself: as TPDE's, halves and soft routines for the rest, no x87
/// arithmetic, and x87 `long double` results in `st(0)` (System V's one x87 aggregate shape).
pub const CAPABILITIES: Capabilities = Capabilities {
    int128: false,
    int128_routines: true,
    float16: false,
    float128: false,
    x87: false,
    x87_aggregates: true,
    quad_aggregates: false,
    // x86-64 compares element by element (`x64/strcmp.rs`); arm64 and wasm refuse them.
    string_compare: true,
};

/// Whether a lowering exists for `target`.
pub fn supports(target: Target) -> bool {
    (matches!(target.cpu, TargetCpu::X64 | TargetCpu::Arm64) && target.os == TargetOs::Linux)
        || target.cpu == TargetCpu::Wasm
}

fn target_of(options: &Options) -> Target {
    options.target.unwrap_or_else(Target::host)
}

fn object_spec(target: Target, options: &Options) -> Result<jaic_object::ObjectSpec, Error> {
    use jaic_object::{Format, Machine, ObjectSpec};

    let (format, machine) = match (target.cpu, target.os) {
        (TargetCpu::X64, TargetOs::Windows) => (Format::Coff, Machine::X64),
        (TargetCpu::X64, TargetOs::MacOS) => (Format::MachO, Machine::X64),
        (TargetCpu::X64, _) => (Format::Elf, Machine::X64),
        (TargetCpu::Arm64, TargetOs::Windows) => (Format::Coff, Machine::A64),
        (TargetCpu::Arm64, TargetOs::MacOS) => (Format::MachO, Machine::A64),
        (TargetCpu::Arm64, _) => (Format::Elf, Machine::A64),
        (TargetCpu::Wasm, _) if target.memory32 => (Format::Wasm, Machine::Wasm32),
        (TargetCpu::Wasm, _) => (Format::Wasm, Machine::Wasm64),
        _ => return Err(check::unsupported(format!("the {:?} target", target.cpu))),
    };

    // The build version LLVM's objects record: `-macos_version`, `MACOSX_DEPLOYMENT_TARGET`, else
    // 11.0. Without it Apple's linker warns that it assumes macOS.
    let macos_min = (format == Format::MachO).then(|| {
        let version =
            jaic_native::macos_deployment_target(options.codegen.macos_version.as_deref());
        let mut parts = version.split('.').map(|p| p.parse::<u16>().unwrap_or(0));

        (parts.next().unwrap_or(11), parts.next().unwrap_or(0))
    });

    Ok(ObjectSpec {
        format,
        machine,
        macos_min,
        function_sections: options.codegen.function_sections == Some(true),
    })
}

/// [`prepare`], keeping in `program` which foreign symbols it references when the check
/// found that out, so no later walk asks again.
fn prepare_mut(program: &mut Program, options: &Options) -> Result<Target, Error> {
    check::check_options(options)?;

    let target = target_of(options);

    if let Some(used) = check::scan_finding(program, target, &CAPABILITIES)? {
        program.released_references = Some(used);
    }

    Ok(target)
}

/// Everything before code is made: the options and the program are checked, so `program` is
/// whole for another backend when this one refuses.
fn prepare(program: &Program, options: &Options) -> Result<Target, Error> {
    check::check_options(options)?;

    let target = target_of(options);

    check::scan(program, target, &CAPABILITIES)?;
    Ok(target)
}

/// Compiles `program` to assembly text at `path`, through `Text` and `AsmSink`: x86-64 System V,
/// arm64, or wasm (see [`wasm::emit_text`]). For tests: the C driver assembles and links it.
///
/// # Errors
/// [`Error::Unsupported`] before anything is released when the build needs what this backend
/// does not compile; `program` is then whole, for another backend.
pub fn emit_text(program: &mut Program, options: &Options, path: &Path) -> Result<(), Error> {
    emit_text_with(program, options, path, func::alloc::Choice::Greedy)
}

/// [`emit_text`] on the register allocator `allocator`: tests compare the reference allocator's
/// programs with the real one's.
///
/// # Errors
/// As [`emit_text`].
pub fn emit_text_with(
    program: &mut Program,
    options: &Options,
    path: &Path,
    allocator: func::alloc::Choice,
) -> Result<(), Error> {
    let target = prepare_mut(program, options)?;
    let spec = object_spec(target, options)?;

    if target.cpu == TargetCpu::Wasm {
        return wasm::emit_text(program, target, spec, CAPABILITIES, path);
    }

    let text = compile_text(program, target, spec, allocator)?;

    std::fs::write(path, text)?;
    Ok(())
}

/// The x86-64 or arm64 assembly text of `program`, already checked for `target`.
fn compile_text(
    program: &mut Program,
    target: Target,
    spec: jaic_object::ObjectSpec,
    allocator: func::alloc::Choice,
) -> Result<String, Error> {
    let names = symbols::NameTable::of(program);
    let mut sink = jaic_object::text::AsmSink::new(spec);

    lower_into(program, &names, target, &mut sink, allocator, false, None)?;
    Ok(sink.text())
}

/// Lowers `program` (already checked for the x86-64 or arm64 `target`) into `sink`: the symbols,
/// the data, then every function through the text emitters or, with `binary`, the binary
/// encoders. Returns the frame of each function, with its unwind rows where they were made.
fn lower_into<'a>(
    program: &mut Program,
    names: &'a symbols::NameTable,
    target: Target,
    sink: &mut dyn jaic_object::ObjectSink<'a>,
    allocator: func::alloc::Choice,
    binary: bool,
    debug_info: Option<&str>,
) -> Result<Vec<jaic_object::FrameRows>, Error> {
    // Calls look signatures up after the bodies are taken: keep each one.
    for (i, f) in program.funcs.iter().enumerate() {
        if let (Some(f), Some(slot)) = (f, program.reserved_sigs.get_mut(i))
            && slot.is_none()
        {
            *slot = Some(f.sig.clone());
        }
    }

    let symbols = symbols::Symbols::declare(sink, program, names, target);
    let arch = target.arch().expect("`prepare` checked the architecture");
    let funcs = program.take_funcs();
    let units = units::plan_units(&funcs, &program.func_keys);
    // Only the binary path writes debug information.
    let mut writer = match debug_info.filter(|_| binary) {
        Some(producer) => Some(debug::debug_writer(target, producer)?),
        None => None,
    };
    // Whether each global is visible outside the object, read before the globals are freed.
    let external: Vec<bool> = program.globals.iter().map(|g| g.export.is_some()).collect();

    data::define_data(sink, program, &symbols)?;
    program.release_globals();

    if binary && sink.spec().format == jaic_object::Format::Coff {
        data::define_exports(sink, &funcs, target);
    }

    let bodies: Vec<std::sync::Mutex<Option<jaic::ir::Func>>> =
        funcs.into_iter().map(std::sync::Mutex::new).collect();
    let env = func::lower::Env {
        program: &*program,
        symbols: &symbols,
        conv: abi::call_conv(arch, target.is_apple()),
        arch,
        target,
        allocator,
        plans: func::lower::PlanCache::default(),
        debug: writer.is_some(),
    };

    let frames = if binary {
        units::compile_bin(&env, &bodies, &units, CAPABILITIES, sink, writer.as_mut())?
    } else if target.cpu == TargetCpu::Arm64 {
        units::compile_a64_text(&env, &bodies, &units, CAPABILITIES, sink)?
    } else {
        units::compile_x64_text(&env, &bodies, &units, CAPABILITIES, sink)?
    };

    // Only now is it known which files' checks were lowered.
    data::define_file_names(sink, env.program, &symbols);

    if let Some(writer) = writer {
        // The debug information reads each function's name, file and variables.
        program.restore_funcs(
            bodies
                .into_iter()
                .map(|b| {
                    b.into_inner()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                })
                .collect(),
        );
        writer
            .finish(
                program,
                &|g| {
                    let have = external.get(g.0 as usize)?;

                    Some((symbols.global(g), *have))
                },
                sink,
            )
            .map_err(Error::Failed)?;
    }

    Ok(frames)
}

/// Compiles `program` (already checked for the x86-64 or arm64 `target`) to the object `path`
/// through the binary encoders and the object writer of `spec`, with its unwind tables.
fn compile_binary(
    program: &mut Program,
    target: Target,
    spec: jaic_object::ObjectSpec,
    path: &Path,
    scratch: &Path,
    debug_info: bool,
) -> Result<(), Error> {
    std::fs::create_dir_all(scratch)?;

    let names = symbols::NameTable::of(program);
    let unwind = jaic_object::unwind_writer(&spec)?;
    let mut sink = jaic_object::create(spec, scratch)?;
    let frames = lower_into(
        program,
        &names,
        target,
        &mut *sink,
        func::alloc::Choice::Greedy,
        true,
        debug_info.then_some(PRODUCER),
    )?;

    if let Some(mut unwind) = unwind {
        for rows in frames {
            unwind.add_rows(rows);
        }

        unwind.finish(&mut *sink)?;
    }

    sink.finish(path)?;
    Ok(())
}

/// The `DW_AT_producer` of the debug information.
const PRODUCER: &str = "jaic (direct)";

/// The environment variable (`jacket_config::env::DIRECT_ASSEMBLER`) that makes
/// [`emit_objects`] write assembly text and assemble it with the C compiler it names (`cc`):
/// the test seam that runs whole Jai programs through the lowering until the binary encoders
/// land.
pub const ASSEMBLER_VAR: &str = jacket_config::env::DIRECT_ASSEMBLER.name;

/// Assembles `text` into the object `path` with `cc`.
fn assemble(cc: &str, text: &str, path: &Path) -> Result<(), Error> {
    let source = path.with_extension("s");

    std::fs::write(&source, text)?;

    let out = std::process::Command::new(cc)
        .arg("-c")
        .arg(&source)
        .arg("-o")
        .arg(path)
        .output()
        .map_err(|e| Error::Failed(format!("{cc}: {e}")))?;

    if !out.status.success() {
        return Err(Error::Failed(format!(
            "{cc} could not assemble {}: {}",
            source.display(),
            String::from_utf8_lossy(&out.stderr)
        )));
    }

    Ok(())
}

/// The binary wasm function bodies of `program` (see [`wasm::emit_bodies`]): the binary path
/// before a wasm object writer exists, for tests.
///
/// # Errors
/// What [`emit_text`] refuses; a target that is not wasm.
pub fn emit_wasm_bodies(program: &Program, options: &Options) -> Result<Vec<wasm::Body>, Error> {
    let target = prepare(program, options)?;

    if target.cpu != TargetCpu::Wasm {
        return Err(Error::Failed("binary bodies are for wasm targets".into()));
    }

    wasm::emit_bodies(program, target, object_spec(target, options)?, CAPABILITIES)
}

/// Compiles `program` to object files and returns their paths.
///
/// # Errors
/// [`Error::Unsupported`] before anything is released when the build needs what this backend
/// does not compile; `program` is then whole, for another backend. [`Error::Failed`] naming the
/// missing object writer or encoder until those parts land.
pub fn emit_objects(
    program: &mut Program,
    options: &Options,
    path: &Path,
) -> Result<Vec<PathBuf>, Error> {
    if let Some(cc) = jacket_config::env::DIRECT_ASSEMBLER.get() {
        let target = prepare_mut(program, options)?;
        let spec = object_spec(target, options)?;

        if target.cpu == TargetCpu::Wasm {
            // wasm needs no assembler: its encoder and object writer exist.
            with_scratch(path, |scratch| {
                wasm::emit_object(
                    program,
                    target,
                    spec,
                    CAPABILITIES,
                    path,
                    scratch,
                    options.debug_info.then_some(PRODUCER),
                )
            })?;

            return Ok(vec![path.to_path_buf()]);
        }

        let text = compile_text(program, target, spec, func::alloc::Choice::Greedy)?;

        assemble(&cc, &text, path)?;

        return Ok(vec![path.to_path_buf()]);
    }

    let target = prepare_mut(program, options)?;
    let spec = object_spec(target, options)?;

    with_scratch(path, |scratch| {
        if target.cpu == TargetCpu::Wasm {
            wasm::emit_object(
                program,
                target,
                spec,
                CAPABILITIES,
                path,
                scratch,
                options.debug_info.then_some(PRODUCER),
            )
        } else {
            compile_binary(program, target, spec, path, scratch, options.debug_info)
        }
    })?;

    Ok(vec![path.to_path_buf()])
}

/// Runs `write` with the directory the object writer spools section bytes in (`path` with the
/// extension `scratch`), and removes the directory afterwards, whether or not `write` worked.
fn with_scratch(path: &Path, write: impl FnOnce(&Path) -> Result<(), Error>) -> Result<(), Error> {
    let scratch = path.with_extension("scratch");
    let written = write(&scratch);
    let removed = match std::fs::remove_dir_all(&scratch) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::from(e)),
        _ => Ok(()),
    };

    written.and(removed)
}
