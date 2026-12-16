# Compile speed

Where `jaic` spends time turning source into an executable, and the choices that keep it fast. `jaic -timings_raw` prints where the time went ([jaic CLI](../tools/cli.md#timings)).

This page quotes no seconds, because they follow the machine and its load. Costs are instructions executed (valgrind's cachegrind, single-threaded: `tools/bench/gate.py`) and allocations (`jaic-alloc:` lines of `-timings_raw`), which are the same on every run for the same binary and workload. `gen-60k` and `gen-300k` are `tools/benchgen.py` programs of 60,000 and 300,000 lines. To reproduce a figure, run the gate before and after a change ([performance gate](../tools/perf-gate.md)) and compare the counts.

An `-O0` build is: front end (parse, sema, compile-time code), codegen (IR to LLVM to machine code, one thread per unit), then link. Optimized builds add the optimizer and split the program into modules first.

## What keeps builds fast

Choices that matter at `-O0`:

- **FastISel** (`use_fast_isel`, `jaic-llvm/src/lib.rs`). LLVM's default instruction selector dominated codegen.
- **Narrow results are extended** so FastISel keeps the function: Jai-convention `i8`/`i16` results are `zeroext` (AArch64 FastISel selects a narrow return only when marked). C-convention results are not marked, because a C callee need not extend and the call site would assume it did. Find remaining fallbacks with `llc -O0 -fast-isel -fast-isel-report-on-fallback` on `-emit_ir` output; most are functions returning several values.
- **Lazy declarations**: a codegen unit declares only the symbols it references. Look up symbols by name only after `declare_named`, and don't iterate the whole program per unit.
- **Unit size** is 5,000 instructions (`INSTS_PER_UNIT`), up to three units per core (`UNITS_PER_CORE`). Total CPU is the same for any unit count, so the time a build takes is parallel efficiency: on a machine with efficiency cores, equal shares per core leave the slow cores finishing last, and extra units let fast cores take more. A build with one thread keeps one unit.
- **Direct `ld` on macOS** for plain executable links ([native linking](../native/native-linking.md)).
- **Verifier off in release** (`-dev_verify_ir` turns it on), no LLVM value names, no `dsymutil` at `-O0` on macOS.
- **Cheap null checks**: a compare and branch to a shared helper, skipped for a pointer an earlier access already went through on every path to it (`ir::NullChecks`).
- **Constant data** becomes one `const_string`, not one `ConstantInt` per byte.
- **Small copies and fills** in unoptimized runtime code are emitted as loads and stores, because FastISel turns `memcpy` into a library call.
- **Leak at exit**: builds and `-check` forget the LLVM objects and the `Compiler` (`LeakOnExit`). `-interp` still drops.

Choices in the front end:

- **Real paths are remembered** (`SourceState::canon`); only paths that resolved are kept, since a metaprogram can write a file later.
- **Dead platform branches** of library files are not lexed or parsed (`lexer::lex_for_target`).
- **Library procedure bodies and constant values are parsed on first use** ([parser](parser.md#deferred-bodies-and-values)): most of the standard library a program loads is never used, and generated bindings such as `POSIX` declare tens of thousands of constants and foreign procedures.
- **Body lowering allocates only what a body uses**: the context slot is made on first use, a name bound to one entity and a one-step member path are kept inline (`few::Few`), and a direct call builds only its result types, not a whole IR signature. `body_allocations.rs` holds the empty program's `jaic-alloc: bodies` to a budget.
- **A name that is not found skips the cycle report** unless some item has waited on a constant still being computed (`Epochs::items_blocked`); building the list of every import to search cost 1.8% of the `gen-300k` front end.
- **Compound assignment to a local or a resolved global** (`x += 1`) takes the target's type from the variable instead of checking the target once more to learn it, before it looks for an `operator +=`. On `gen-60k` the front end makes 2.4% fewer allocations for locals (1195 k to 1167 k, 1560 M to 1545 M instructions) and 1.8% fewer for globals (1167 k to 1146 k, 1545 M to 1532 M); on `gen-300k` 2.9% and 2.2% fewer (4949 k to 4807 k to 4703 k, 6355 M to 6279 M to 6214 M instructions).
- **A conversion site measures its expression only when a suggestion needs it.** `convert::Site` keeps the expression and works out its written extent (parentheses included) and whether it reads as one unit when a wrap suggestion is built, not at each conversion. On `gen-60k` the front end runs 1.9% fewer instructions (1532 M to 1503 M) and on `gen-300k` 2.2% fewer (6214 M to 6075 M).
- **Missing module names are remembered** per `namespace_generation`, so repeated misses don't re-walk re-exports.
- **A block knows it was terminated** (`Block::terminated`), so `ir::Builder::push` reads a flag of the block it is writing instead of probing a set, and a block's first instruction reserves room for eight (`FIRST_BLOCK_INSTS`) instead of growing from four.
- **Escape analysis reads a function once** unless a fact arrived after an instruction asked for it (`ir/escapes.rs`): a use laid out before its definition, or a load before the store it follows.
- **A declaration that read no runtime storage records nothing** (`finish_runtime_storage_entity`), so resolving a name takes no map entry.
- **A name looked up from a body** walks the plain body scopes without the import, `using` and pending-item checks only module and file scopes need, and a name that is one local is answered there. What a lookup from a file or module scope finds is remembered per `namespace_generation` (`caches.scope_hits`). It is not remembered with the editor attached, during a re-export search, with an unresolved or mapped import, for a `using` member, or when the answer is a `name :: other;` alias, whose standing as an overload depends on how far `other` is resolved. On `gen-60k` the front end runs 4.4% fewer instructions (1632 M to 1560 M) and on `gen-300k` 5.0% fewer (6687 M to 6355 M, wall 1294 to 1249 ms).

### Parallel lex and parse

`parse_ahead.rs` lexes and parses files on worker threads while sema runs. At the start it queues the files a compile loads first; workers discover further `#load`/`#import` paths as they parse.

Sema asks for a file through `ParseAhead::claim(canonical path)`:

- finished: it takes the parse and rewrites file ids in the tree (`ast/relocate.rs`);
- still being parsed: it waits;
- not predicted (a computed `#load`), a second instance of a file loaded into another module, or any failure: it parses inline. Parse errors always come from this path.

The crawl follows only the branch of an `#if` on `OS`, `CPU` or `ARCHITECTURE` that holds for the target, and both branches of any other condition. On Linux x86-64 this skips the four other architectures' POSIX declaration files (about 4 MB of source): `hello` front end allocation 190 MB to 96 MB.

Relocation is a walk of the whole tree on the sema thread, about 3 to 5% of it; `Relocator` is generic over its `SpanMap`, so the file-id rewrite is not a virtual call per span (1 to 2% of `gen-60k`'s front end).

Output matches a serial run. File ids are assigned when sema claims a file, not when a worker finishes, because debug info, spans and the type table follow the id. The editor, non-native file systems and wasm always parse serially.

`-serial_parse` turns the workers off; `-parse_threads N` sets their number (both also in `[experimental]` of `jacket.toml`). Real programs wait only milliseconds in `claim`, so the default thread count stays.

### Name lookup in sema

Every file of a module writes its own `#import "Basic";` into the module scope, so a program of many files has hundreds of imports in one scope, and a lookup of a procedure's name (which keeps going to find overloads) asked all of them. Fixes that keep answers and diagnostics the same:

- **Each module once.** A scope with more than 16 imports gets an `import_plan` (`scope/lookup.rs`): the indices to ask, which are every filtered import and the first unfiltered import of each module. It is kept per `namespace_generation` in `NameCaches::import_plans`. The editor's unused-import lint records each import, so it keeps asking all.
- **A scope's imports holding no match is remembered** (`scope_misses`), whether or not the scope declares the name.
- Scopes with nothing pending (blocks and procedures) skip the "is this name final" pre-check.
- `warn_declarations_hiding_imports` asks each imported module once per name.
- `finalize_runtime_configuration` skips its walk over reachable IR when the temporary storage size is the default and nothing was captured at another size.
- `param_is_code` caches by procedure, type span and name, and finds the type a plain name stands for by looking it up (one declared type), not by evaluating it as an expression with a thunk context.

### Lexer and interner

- **The interner hashes a spelling once.** The shards and each thread's cache are the same flat open-addressing `Table` (`intern.rs`) that stores the hash, so a cache miss, a shard hit and a grow never hash again. Slots come from the top bits of a multiply, because `FxHasher`'s low bits cluster under linear probing.
- `at_leading_dot_float` checks for `.digit` before scanning back over parentheses.
- A `Token` is 40 bytes: `Tok::Int` holds a `u64` (the lexer rejects larger literals), since a `u128` makes the enum 16-byte aligned.
- Punctuation is matched with one masked word compare; `FxHasher` reads a key's tail with two overlapping loads; identifiers, blank runs and line comments are scanned with slice loops.

### Interpreter speed

Compile-time code is mostly standard-library code, so its cost is interpreted instructions (`-profile`). Fixing a stdlib path often beats tuning the interpreter: `String_Builder` appends and `array_resize` clearing (one `memset` for plain-data elements) are examples. See [interpreter](interpreter.md#code-form).

### Debug builds: link

`ld` dominates the link. Most of it is reading `.tbd` files for the frameworks (`AppKit` pulls in `Foundation` and the private frameworks they re-export), and every framework on the line is needed. Going to `ld` without `cc` saves a few milliseconds. Measured and not worth it: `-dead_strip`, `-S`, `-no_deduplicate`, `-no_compact_unwind`, `-no_function_starts`, `-no_uuid`, `-fixup_chains`, `-ld_classic`, more or fewer objects, and `ld64.lld`. `-lm` and `libclang_rt.osx.a` stay on the direct line because `cc` passes them.

Debug info stays at full detail: line-tables-only loses `frame variable`, and skipping `LiveDebugValues` has no per-function switch and loses locations in functions that fell back to SelectionDAG.

### Optimized builds

No single optimizer pass dominates, and turning off vectorization, unrolling or function merging each moves it very little. The share of each pass, and what in the IR costs, is in [where LLVM spends its time](../native/llvm-backend.md#where-llvm-spends-its-time). What helps is doing less work and using idle cores:

- **Dead code is not lowered.** A split build lowers only what the entry points reach (`partition::classify`); code only compile-time execution ran is skipped.
- **Failure code is built without optimization.** Procedures with the `@Cold` note (`assert_helper`, the default assertion handler) and the check reporter, and what only they reach, form a module written at `-O0`.
- **Optimized builds are split before the optimizer** into up to `MAX_OPT_UNITS` (8) modules of about `OPT_INSTS_PER_UNIT` (20,000) instructions, each optimized on its own thread (`partition.rs`, [LLVM backend](../native/llvm-backend.md)). `-codegen_units 1` or `-no_split` restores whole-program optimization.
- **Machine code is split finer.** One optimized module's code generation is split by size at 3,500 instructions.

More modules compile faster but the programs run slower (measured on `jaison` and `jai-xml` from `benchmarks/runtime-projects`), and a larger import budget for each module did not recover it. So the two constants stay. Time inside the threaded build can't be had from `-time-passes` (a global lock); run `opt` and `llc` on a single-module `-emit_ir` file instead.

### Allocator

The global allocator is `memory_limit::CountingAllocator<A>`, which counts live bytes for `JAIC_MEMORY_LIMIT` and forwards to `A`. `A` is mimalloc through the `jaic-cli` feature `mimalloc`, on with both LLVM features. It is faster overall at the cost of some peak memory.

On macOS the `mimalloc` crate's `override` feature also replaces `malloc` and `free`, so LLVM's C++ allocations use mimalloc too. That registers a malloc zone whose `reinit_lock` hook is null, which crashed every `fork` (compile-time `run_command`). `jaic_llvm::fix_malloc_zone_for_fork` (`malloc_zone.rs`) patches it first thing in `main`.

### Ideas tried and not adopted

- Queuing `#load`/`#import` from the token stream right after lexing: it only helps the one workload that starves the parse workers and costs a little on the rest.
- A bump arena for worker allocations: every `dealloc` in the process then compares against the arena range, slowing the other workloads and the serial path, and dropped trees never return memory.
- Recycling the instruction buffers of finished functions for the next function's blocks (`ir::Builder`): a function must still leave with exactly sized blocks, and that copy cost what the avoided growth saved. Allocation inside `lower_body` is about 14% of a game2d `-check` and spread over dozens of sites, none above 1%; `-timings_raw` prints `jaic-alloc: bodies` to measure a change to it.
- Keeping `ir::Builder`'s entry slots in a separate buffer and its terminated-block set (now a flag of `Block`) and allocation extents in dense vectors: instructions did not move, and allocated blocks rose about 4% (a vector made for every builder, a prelude vector and a growing entry buffer per function with slots, against a hash set or map that allocates only when written). The gate counts blocks, so a change here must not raise `jaic-alloc: total`.
- Resolving body-local names from a per-body table filled at declaration: on gen-300k a local is found after 2.0 scopes on average (56% of lookups), so a table saves one scope step and one hash probe per lookup, about 0.3% of the instructions, and has to stay right for backtick declarations (they land in the caller's scope), `using` entries (a scope with one takes the slow path), and code inserted from `#code` (its scopes declare into another scope).
- Reserving the final `FileId` before parsing: it would make output depend on timing unless ids are reserved when the parent is declared, which leaves holes in the file table. `relocate` is small enough to keep.
- Cloning a second instance of a file instead of re-parsing it, and a per-thread interner: both cost about what they save.
- Removing the parse mutex in `split.rs`: more memory, no gain.
- Queuing a parsed file's imports at the front of the parse queue, and comparing identifiers in the interner with word loads: no change.
- Overlapping codegen with the front end: nothing in `Program` is final until the workspace completes, because metaprograms can still change it.
- Reusing objects between builds: not implemented. Source-module identity is insufficient for a library cache (generated specializations can depend on user types and constants, internal symbols contain program indices, and `partition::flat` balances the complete program). Keying the exact LLVM module after lowering keeps names and partitions, but a symbol-renumbering insertion misses every unit, it pays lowering, serialization and hashing on every build, and a prototype did not reach a 10% reduction in instructions on both nontrivial applications. A key must cover the compiler and LLVM identities, target/CPU/features, ABI, optimization, check and sanitizer settings, globals, relocations and debug data; reused objects must be copied to each output's retained object paths so macOS debug maps survive. `jaic_native::backend::stamp` checks ABI compatibility only. See [LLVM proof boundaries](../native/llvm-backend.md#additional-facts-proof-boundary).

### Front-end changes measured

`jaic -check -serial_parse` on `tools/benchgen.py --lines 60000 --seed 1` and `--lines 300000 --seed 1`, instructions retired (`/usr/bin/time -l`) and the blocks Rust code requested (`jaic-alloc: total` of `-timings_raw`), median of 3 runs on an Apple M-series Mac. Two runs of the same binary differ by up to 0.5% in instructions, so a step under that is read from the allocations or from timing the function itself.

| Step | gen-60k instructions (M) | gen-300k instructions (M) | gen-60k / gen-300k blocks (k) |
| --- | ---: | ---: | ---: |
| before | 1849 | 6435 | 1256 / 4803 |
| escape analysis reads a function once | 1856 | 6465 | 1256 / 4803 |
| terminated flag in `Block`, room for eight | 1805 | 6340 | 1232 / 4693 |
| no entry for a declaration without runtime storage | 1807 | 6298 | 1232 / 4693 |
| `param_is_code` looks a name up | 1801 | 6287 | 1220 / 4634 |

The escape analysis is 0.6% of a gen-300k check (14,000 calls over 1.7 million instructions), too small to show in the total. The terminated flag alone takes 1.7% off the instructions; room for eight takes off 1.1% more and 3.5% of the blocks the bodies request, for 1% more bytes. Room for 12 to 32 saves fewer blocks per extra byte and no more instructions.

## Code generators

Unoptimized builds can be written by LLVM, Cranelift (the default) or TPDE ([TPDE backend](../native/tpde-backend.md)). The [TPDE backend](../native/tpde-backend.md#speed) page has the measurements with `bench compile --backends llvm,cranelift,tpde` ([benchmarks](../tools/benchmarks.md)).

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

TPDE's codegen is 0.41 to 0.50 of LLVM's and the whole build 0.73 to 0.91; its programs run in 0.67 to 0.89 of LLVM's `-O0` time. Cranelift's programs are the slowest (1.2 to 1.6 times LLVM's). With debug information on, TPDE's codegen is 0.29 to 0.40 of LLVM's, and on one thread 0.27 to 0.29.

TPDE writes the object in a small fraction of the instructions LLVM's code generator runs, so building the LLVM module it reads is now its largest stage: about half its codegen work, the same as LLVM spends on it. On `gen-300k` the front end is most of TPDE's build. The [TPDE backend](../native/tpde-backend.md#speed) page has the stage breakdown.

## Measuring and changing

- Measure with `jaic x.jai -exe out -timings_raw` on an idle machine, five or more warm runs, alternating the old and new compiler and comparing medians. `PYTHONPATH=tools python3 tools/bench/main.py compile` runs corpus projects and `benchmarks/compile/` ([benchmarks](../tools/benchmarks.md)); `tools/benchgen.py --lines 600000 --files 120 --seed 1` makes a large generated program.
- Profile sema on one thread with inlined frames: build with `CARGO_PROFILE_RELEASE_DEBUG=1`, record with `xcrun xctrace record --template 'Time Profiler' --launch -- jaic -check -serial_parse main.jai` and symbolicate with `atos -i` (`sample` misses part of a short run). Otherwise use samply.
- To change what the parse crawl follows, edit `Shared::collect` in `parse_ahead.rs`, and keep it a guess that never changes what sema loads. `parse_ahead::tests::relocated_parse_equals_serial_parse` checks bit-exactness.
- Compare ISel strategies with `llc -O0 -global-isel=0` on `-emit_ir` output.
- Runtime performance must not regress: compare `benchmarks/runtime` and `runtime-projects` binaries built by each compiler, interleaved, and check the allocation counts of `tools/bench/gate.py`.

## Flags

- `-codegen_units N`, `-dev_verify_ir`, `JAIC_DSYM`: see [LLVM backend](../native/llvm-backend.md#options-and-constants) and [debug info](../native/debug-info.md).
- `-timings_raw`, `-serial_parse`, `-parse_threads N`.
- `jaic-cli` feature `mimalloc`.

## Requirements

LLVM 23 through `inkwell`, and the system linker.
