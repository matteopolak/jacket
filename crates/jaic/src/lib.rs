//! Jai compiler core.
//!
//! Pipeline: `lexer` → `parser` (→ `ast`) → `sema` (demand-driven typing into
//! the checked tree) → `ir` (lowered procedures) → `interp` (compile-time
//! execution, scripting, browser) or the LLVM backend in `jaic-llvm`.
//!
//! Where `jaic` spends time turning source into an executable, and the choices that keep it fast. `jaic -timings_raw` prints where the time went (jaic CLI).
//!
//! This page quotes no seconds, because they follow the machine and its load. Costs are instructions executed (valgrind's cachegrind, single-threaded: `tools/bench/gate.py`) and allocations (`jaic-alloc:` lines of `-timings_raw`), which are the same on every run for the same binary and workload. `gen-60k` and `gen-300k` are `tools/bench/benchgen.py` programs of 60,000 and 300,000 lines. To reproduce a figure, run the gate before and after a change (performance gate) and compare the counts.
//!
//! An `-O0` build is: front end (parse, sema, compile-time code), codegen (IR to LLVM to machine code, one thread per unit), then link. Optimized builds add the optimizer and split the program into modules first.
//!
//! ## What keeps builds fast
//!
//! Choices that matter at `-O0`:
//!
//! - **`FastISel`** (`use_fast_isel`, `jaic-llvm/src/lib.rs`). LLVM's default instruction selector dominated codegen.
//! - **Narrow results are extended** so `FastISel` keeps the function: Jai-convention `i8`/`i16` results are `zeroext` (`AArch64` `FastISel` selects a narrow return only when marked). C-convention results are not marked, because a C callee need not extend and the call site would assume it did. Find remaining fallbacks with `llc -O0 -fast-isel -fast-isel-report-on-fallback` on `-emit_ir` output; most are functions returning several values.
//! - **Lazy declarations**: a codegen unit declares only the symbols it references. Look up symbols by name only after `declare_named`, and don't iterate the whole program per unit.
//! - **Unit size** is 5,000 instructions (`INSTS_PER_UNIT`), up to three units per core (`UNITS_PER_CORE`). Total CPU is the same for any unit count, so the time a build takes is parallel efficiency: on a machine with efficiency cores, equal shares per core leave the slow cores finishing last, and extra units let fast cores take more. A build with one thread keeps one unit.
//! - **Direct `ld` on macOS** for plain executable links (native linking).
//! - **Verifier off in release** (`-dev_verify_ir` turns it on), no LLVM value names, no `dsymutil` at `-O0` on macOS.
//! - **Cheap null checks**: a compare and branch to a shared helper, skipped for a pointer an earlier access already went through on every path to it (`ir::NullChecks`).
//! - **Constant data** becomes one `const_string`, not one `ConstantInt` per byte.
//! - **Small copies and fills** in unoptimized runtime code are emitted as loads and stores, because `FastISel` turns `memcpy` into a library call.
//! - **Leak at exit**: builds and `-check` forget the LLVM objects and the `Compiler` (`LeakOnExit`). `-interp` still drops.
//!
//! Choices in the front end:
//!
//! - **Real paths are remembered** (`SourceState::canon`); only paths that resolved are kept, since a metaprogram can write a file later.
//! - **Dead platform branches** of library files are not lexed or parsed (`lexer::lex_for_target`).
//! - **Library procedure bodies and constant values are parsed on first use** (parser): most of the standard library a program loads is never used, and generated bindings such as `POSIX` declare tens of thousands of constants and foreign procedures.
//! - **Body lowering allocates only what a body uses**: the context slot is made on first use, a name bound to one entity and a one-step member path are kept inline (`few::Few`), and a direct call builds only its result types, not a whole IR signature. `body_allocations.rs` holds the empty program's `jaic-alloc: bodies` to a budget.
//! - **A name that is not found skips the cycle report** unless some item has waited on a constant still being computed (`Epochs::items_blocked`); building the list of every import to search cost 1.8% of the `gen-300k` front end.
//! - **Compound assignment to a local or a resolved global** (`x += 1`) takes the target's type from the variable instead of checking the target once more to learn it, before it looks for an `operator +=`. On `gen-60k` the front end makes 2.4% fewer allocations for locals (1195 k to 1167 k, 1560 M to 1545 M instructions) and 1.8% fewer for globals (1167 k to 1146 k, 1545 M to 1532 M); on `gen-300k` 2.9% and 2.2% fewer (4949 k to 4807 k to 4703 k, 6355 M to 6279 M to 6214 M instructions).
//! - **A conversion site measures its expression only when a suggestion needs it.** `convert::Site` keeps the expression and works out its written extent (parentheses included) and whether it reads as one unit when a wrap suggestion is built, not at each conversion. On `gen-60k` the front end runs 1.9% fewer instructions (1532 M to 1503 M) and on `gen-300k` 2.2% fewer (6214 M to 6075 M).
//! - **One pass looks for both TYPECHECKED names.** Adding a file asks whether its text spells `Message_Typechecked` or `compiler_get_nodes` anywhere, comments and strings included, since those set the flags `may_export_typed_code` reads. That was two `str::contains` passes over every file; it is now one search that moves a window of 18 bytes by a table of what two bytes can follow (`names_in`), and skips a name it no longer needs. Instructions with `-check -serial_parse -threads 1`: hello 153.71 M to 153.29 M, 20k constants 287.65 M to 287.04 M, POSIX `linux-x64-core.jai` and `linux-x64.jai` 438.55 M to 437.69 M, `examples/game2d/game` 1712.02 M to 1708.94 M. Deriving the facts from lexer tokens would change which files set the flags (the lexer skips comments and dead platform branches, and not every added file is lexed), and scanning on first read saves nothing: the first checked body reads the flags, and by then every loaded file must have been scanned.
//! - **A field's builtin type name is read, not checked as an expression.** `eval_type` looks a bare name up like any other name and, when the one thing it finds is a root-scope type constant (`s32`, `u8`, `string`), answers with that type. A struct, procedure or block that declares the name, a `using` field's constant and a polymorphic parameter all shadow it, because the lookup finds them first. Checking the name as an expression built a function context, a scope and an operand: about 3.7 k instructions a field, now about 1 k. The type is recorded for typed code export exactly as checking the expression records it. With the editor attached the name is checked as an expression, since the editor watches each one.
//! - **A lookup from a struct body skips the body when it holds nothing under the name.** A struct scope with no `using` field, no imports or `using`s, nothing pending and no entry for the name is passed over like a block scope, so the lookup starts at the file or module scope and reuses what that scope remembered (`caches.scope_hits`).
//! - **A constant layout `#assert` is answered without evaluating a constant.** `size_of(T) == N`, `align_of(T) == N`, `offset_of(T, "a.b") == N` and `offset_of(T.a) == N`, with `T` a type name and `N` an integer literal, are compared directly (`constant_layout_condition`). Anything else, any error and an attached editor take the general path, so failures read the same. It records the types of the call, the literal and the comparison for typed code export in the order checking them does, so a program that names the typed message still gains. A top-level `#assert` and one in a struct body share `eval_assert_condition`. The check cost about 5.3 k instructions each; most of what is left is laying out the struct on its first use.
//! - **The per-struct field type map stays.** After the changes above its inserts are about 1% of the synthetic below, so a cheaper store would not repay the change.
//!
//!   Instructions of `jaic -check -serial_parse -threads 1`, before and after the three changes above:
//!
//!   | Program | Before | After |
//!   | --- | --- | --- |
//!   | hello world | 153.7 M | 149.0 M |
//!   | 20,000 declarations: 5,000 four-field structs, each with a `size_of`, an `offset_of` and an `align_of` assert | 618.9 M | 466.3 M |
//!   | `#import "POSIX"` (core and `linux-x64.jai`, 2,172 asserts) | 266.4 M | 246.5 M |
//!   | `examples/game2d/game` | 1,711.9 M | 1,653.8 M |
//!
//! - **Compile-time code checks each block only while a second interpreted thread runs.** A mutex or a thunk handed to C used to turn on a budget and baton check at every block for the rest of the build. Now only creating an interpreted thread does. A C thread that calls a thunk raises `Interp::baton_wanted` while it waits, and the running thread offers the baton at its next back-edge or call. On `focus-editor/focus` a build runs 3.6% fewer instructions (23.19 G to 22.35 G with `-threads 1 -serial_parse`).
//! - **TYPECHECKED messages hold only what checked code reads.** Sema notes each member of a code record (`Code_Declaration.type_inst`, `Code_Struct.block`, `Message_Typechecked.all`) that code checked for another workspace reads or takes the address of, through `using` and polymorphic procedures too, and a record's every member when that code asks for its `type_info` or boxes it into `Any` (`Compiler::note_member_read`, `note_type_reflected`). A message leaves out the members, lists and procedure bodies nothing reads, and the nodes only they hold are never built. Reads are noted in the map of the code that made them (`SourceMap::node_reads_outside`), so a workspace's own code does not count for its messages. The code that reads messages is checked before the first one is made: `compiler_wait_for_message` first waits for the body of every procedure whose address the program has taken (`plugin.message = message`), as the first call through it would. A read noted after a message went out does not change that message; procedure bodies are the exception, as they follow in a later message. On `focus-editor/focus` a build runs 15.7% fewer instructions than before the series (23.19 G to 19.54 G with `-threads 1 -serial_parse`; this step 20.47 G to 19.54 G), 12% fewer allocations and peaks 24% lower in memory.
//! - **A library layout `#assert` runs when its type is used.** The bindings write one `#assert size_of(T) == N;` (or `align_of`, `offset_of`) for most structs, and each laid out a struct nothing named, with its fields. In a standard library file, such an assert waits in `CompileTime::parked_asserts` under the file and the name of the type, and joins the asserts the compile runs when that declaration is resolved (`unpark_layout_asserts`); the compile ends with one more `run_top_level` for the last of them. A program that uses the type gets the same error as before. Every assert runs under `dead_code_elimination = .NONE`, with the editor attached, and when the program's code is exported to compile-time code (`may_export_typed_code`). Importing POSIX on Linux x86-64 with `getpid` called: struct layouts 465 to 41, instructions 270.7 M to 228.8 M; hello world 137.3 M to 129.2 M.
//! - **The default lints read nothing twice.** A suppression table of a file of the program is made from the tokens, comments and tree the compile kept, not by lexing and parsing the file again (`Silencer::silences`; `clay-jai` 277.9 M to 255.2 M instructions). `unused_import` counts the words of a file of the module that the compile did not load (another platform's) by scanning the text (`lexer::identifier_counts`, equal to the counts of its tokens for every standard library file) instead of lexing it (`JaiPhysX` 223.5 M to 215.6 M, and 213.3 M with the words counted in a table of their own that probes a hash of the bytes). Over the 56 upstream projects of the corpus check, 15,055 M to 15,012 M.
//! - **Library structs, unions and enums are read when first used.** The parser steps over their bodies like any other constant's value (parser): on Linux x86-64 the 45 files POSIX loads parse in 97.5 M instructions instead of 119.6 M.
//! - **Missing module names are remembered** per `namespace_generation`, so repeated misses don't re-walk re-exports.
//! - **A block knows it was terminated** (`Block::terminated`), so `ir::Builder::push` reads a flag of the block it is writing instead of probing a set, and a block's first instruction reserves room for eight (`FIRST_BLOCK_INSTS`) instead of growing from four.
//! - **Escape analysis reads a function once** unless a fact arrived after an instruction asked for it (`ir/escapes.rs`): a use laid out before its definition, or a load before the store it follows.
//! - **A declaration that read no runtime storage records nothing** (`finish_runtime_storage_entity`), so resolving a name takes no map entry.
//! - **A name looked up from a body** walks the plain body scopes without the import, `using` and pending-item checks only module and file scopes need, and a name that is one local is answered there. What a lookup from a file or module scope finds is remembered per `namespace_generation` (`caches.scope_hits`). It is not remembered with the editor attached, during a re-export search, with an unresolved or mapped import, for a `using` member, or when the answer is a `name :: other;` alias, whose standing as an overload depends on how far `other` is resolved. On `gen-60k` the front end runs 4.4% fewer instructions (1632 M to 1560 M) and on `gen-300k` 5.0% fewer (6687 M to 6355 M, wall 1294 to 1249 ms).
//!
//! ### Parallel lex and parse
//!
//! `parse_ahead.rs` lexes and parses files on worker threads while sema runs. At the start it queues the files a compile loads first; workers discover further `#load`/`#import` paths as they parse.
//!
//! Sema asks for a file through `ParseAhead::claim(canonical path)`:
//!
//! - finished: it takes the parse and rewrites file ids in the tree (`ast/relocate.rs`);
//! - still being parsed: it waits;
//! - not predicted (a computed `#load`), a second instance of a file loaded into another module, or any failure: it parses inline. Parse errors always come from this path.
//!
//! The crawl follows only the branch of an `#if` on `OS`, `CPU` or `ARCHITECTURE` that holds for the target, and both branches of any other condition. On Linux x86-64 this skips the four other architectures' POSIX declaration files (about 4 MB of source): `hello` front end allocation 190 MB to 96 MB.
//!
//! Relocation is a walk of the whole tree on the sema thread, about 3 to 5% of it; `Relocator` is generic over its `SpanMap`, so the file-id rewrite is not a virtual call per span (1 to 2% of `gen-60k`'s front end).
//!
//! Output matches a serial run. File ids are assigned when sema claims a file, not when a worker finishes, because debug info, spans and the type table follow the id. The editor, non-native file systems and wasm always parse serially.
//!
//! `-serial_parse` turns the workers off; `-parse_threads N` sets their number (both also in `[experimental]` of `jacket.toml`). Real programs wait only milliseconds in `claim`, so the default thread count stays.
//!
//! ### Name lookup in sema
//!
//! Every file of a module writes its own `#import "Basic";` into the module scope, so a program of many files has hundreds of imports in one scope, and a lookup of a procedure's name (which keeps going to find overloads) asked all of them. Fixes that keep answers and diagnostics the same:
//!
//! - **Each module once.** A scope with more than 16 imports gets an `import_plan` (`scope/lookup.rs`): the indices to ask, which are every filtered import and the first unfiltered import of each module. It is kept per `namespace_generation` in `NameCaches::import_plans`. The editor's unused-import lint records each import, so it keeps asking all.
//! - **A scope's imports holding no match is remembered** (`scope_misses`), whether or not the scope declares the name.
//! - Scopes with nothing pending (blocks and procedures) skip the "is this name final" pre-check.
//! - `warn_declarations_hiding_imports` asks each imported module once per name.
//! - `finalize_runtime_configuration` skips its walk over reachable IR when the temporary storage size is the default and nothing was captured at another size.
//! - `param_is_code` caches by procedure, type span and name, and finds the type a plain name stands for by looking it up (one declared type), not by evaluating it as an expression with a thunk context.
//!
//! ### Large overload sets
//!
//! A name declared many times (a generated binding, a serializer with one `write` per type) should cost a call the same however many overloads it has, where the answer does not depend on them. Costs below are `valgrind --tool=cachegrind` instructions of `jaic -check -serial_parse` on a synthetic program: N procedures `f :: (a: s64, x: S_i)` and 1,000 calls `f(k, S_j.{})`.
//!
//! - **A struct argument at any of the first four positions narrows the set**, not only the first. A struct converts only to its own type and the types of its `#as` and `using` members, so only the members whose parameter at that position is one of those, or is not a plain struct, can take it. The narrowings of several arguments are intersected. If no narrowed member accepts the call, every member is tried, so diagnostics are unchanged. The 1,000 calls cost 508 M instructions at N = 100 and 4,977 M at N = 1,000 (each call built the failure message of every other member); now 35 M and 54 M.
//! - **A name's earlier declarations are not compared with again.** For a name with 16 or more entities, `check_redeclared` remembers how many entities a new procedure was compared with and which was last, and compares with only those after. Declaring N procedures of one name was N²/2 comparisons, and is now N. A placeholder, a binding or a declaration that is not a procedure takes the full comparison.
//! - **Placeholder lookup is skipped when no placeholder was declared** (`placeholders_declared`); it scanned every entity of the name.
//! - **`expand_interpolation` asks only the members that carry an `@Interpolates` note.** For a set of 16 or more, `interpolating_members` finds them once (`caches.interpolating`), not each string-literal call reading every member's notes.
//!
//! `jaic-stat: redeclaration-entries` and `interpolation-probes` count the comparisons and note reads; `crates/jaic-cli/tests/overload_resolution.rs` holds them, and the candidates matched, to growth with the calls, not with the set.
//!
//! Still growing with the set: each call copies the set's procedure list (`Operand::Procs` is a `Vec`) and compares it with the remembered one, about 20 instructions per member per call (77 k per call at N = 2,000).
//!
//! `jacket test --check-only --os linux Protobuf` checks its large program (`tests/generator.jai`) in 662.6 M instructions, 660.5 M before: its overload sets are small, so these changes do not change it. The unit also finished before them, so the reported failure to finish was not reproduced here.
//!
//! ### Lexer and interner
//!
//! - **The interner hashes a spelling once.** The shards and each thread's cache are the same flat open-addressing `Table` (`intern.rs`) that stores the hash, so a cache miss, a shard hit and a grow never hash again. Slots come from the top bits of a multiply, because `FxHasher`'s low bits cluster under linear probing.
//! - `at_leading_dot_float` checks for `.digit` before scanning back over parentheses.
//! - **A `Token` is 24 bytes** (it was 40). `Tok` is a kind and a four-byte payload: a symbol, a punctuation mark, or a `Lit` index for an integer, float, string or note. The values live in `Literals`, one list per kind, which travels with the tokens in a `TokenList`. The parser reads a value with `lits.str(lit)` and the like. `lexer::tests::a_token_is_small` pins the sizes. The lexer writes 40% fewer bytes per token. On one thread with `-check -serial_parse -threads 1` the instructions fell 0.7% on `hello` (142.2 M to 141.2 M), 0.4% on a 20k-declaration synthetic (676.1 M to 673.3 M), 0.4% on POSIX core with `linux-x64.jai` (449.0 M to 447.4 M) and 0.6% on `examples/game2d/game` (1840.6 M to 1830.0 M), counted with valgrind's instruction count.
//! - The interner's lookup was read for a cheaper hit and left as it is: a hit hashes once, probes one entry, compares the 32-bit tag, and then reads the spelling through the segment table to compare it. Entries that carry the spelling (`&'static str`, 24 bytes instead of 8) were measured and not kept: `-check -serial_parse -threads 1` instructions rose on `hello` (134.35 M to 134.61 M), on POSIX (253.83 M to 254.64 M) and on the 20k-line synthetic (576.106 M to 576.117 M), and allocated bytes rose 1.7% to 5.0% (hello 56.9 MB to 57.9 MB, POSIX 83.1 MB to 87.2 MB), because every table doubles as the shards' and the thread caches' and the larger entries make them grow earlier. The two saved loads cost less than the wider probe and the bigger tables.
//! - Punctuation is matched with one masked word compare; `FxHasher` reads a key's tail with two overlapping loads; identifiers, blank runs and line comments are scanned with slice loops.
//!
//! - **Deferred procedure bodies are not lexed.** A standard library file is lexed as the parser asks for tokens. When the parser defers a body, a byte scan finds its matching `}` and no token is made for the body. `jaic -check -serial_parse -threads 1`, instructions counted by cachegrind: hello world 153.7M to 147.4M, a 20,000-declaration module in the standard library (10,000 constants and 10,000 procedures with bodies) 394.1M to 351.9M, `#import "POSIX"` 266.6M to 266.4M, `examples/game2d/game` 1711.8M to 1686.9M. POSIX is mostly constants and foreign declarations, so there are few bodies to skip. Constant values are still lexed: the parser looks ahead of a value far enough that few of its tokens would be saved.
//!
//! ### Interpreter speed
//!
//! Compile-time code is mostly standard-library code, so its cost is interpreted instructions (`-profile`). Fixing a stdlib path often beats tuning the interpreter: `String_Builder` appends and `array_resize` clearing (one `memset` for plain-data elements) are examples. See interpreter.
//!
//! Where the dispatch goes, from cachegrind (`I refs` of `jaic -check -serial_parse -threads 1`) and callgrind on a build with line tables, on two `#run`-heavy programs (a loop of 20,000 Collatz walks, about 10 M ops; a table of 30,000 records built with `tprint` and `array_add`, about 28 M ops). The front end alone is 154 M instructions for the first.
//!
//! - **Division by a constant** was 20% of the loop's instructions: `DivImm` called `Interp::divide`, which matched on operation and type and built a `Result` per op. A 64-bit division or remainder by a constant that is not zero is now one of four ops (`SDivImm`, `SRemImm`, `UDivImm`, `URemImm`) with nothing left to look at when it runs. A narrower type, or a zero divisor, keeps `DivImm`, whose failure path is out of line (`divide_by_zero`).
//! - **Calls** are the cost of the table program, about 70 instructions per call outside the callee's own ops, in `run_code`, the setup of `run_ops` and `enter`/`leave_frame`, plus `trace_enter` when the program keeps stack traces. Several small changes there (iterator-free argument copies) moved nothing and were dropped. A real gain needs callees to run in the caller's loop instead of a nested `run_ops`; that touches traps, suspension and the profile, and is not done.
//! - **Loads and stores** spend 12 to 15 instructions on the checks for dead stack frames and freed heap blocks. They stay: they are what reports a use after return or after free.
//! - The `examples/` programs that use `#run` (`compile-time-record`, `metaprogramming/compile_time.jai`, `raymarch`) spend nearly everything in the lexer and the module index, not the interpreter, and are unchanged.
//!
//! | Program | Instructions before | After |
//! | --- | --- | --- |
//! | `#run` loop of Collatz walks (`-check`) | 664.9 M | 523.4 M |
//! | `#run` table of 30,000 records (`-check`) | 2,076.6 M | 2,071.3 M |
//! | `examples/compile-time-record` (`-check`) | 153.6 M | 153.6 M |
//!
//! ### Debug builds: link
//!
//! `ld` dominates the link. Most of it is reading `.tbd` files for the frameworks (`AppKit` pulls in `Foundation` and the private frameworks they re-export), and every framework on the line is needed. Going to `ld` without `cc` saves a few milliseconds. Measured and not worth it: `-dead_strip`, `-S`, `-no_deduplicate`, `-no_compact_unwind`, `-no_function_starts`, `-no_uuid`, `-fixup_chains`, `-ld_classic`, more or fewer objects, and `ld64.lld`. `-lm` and `libclang_rt.osx.a` stay on the direct line because `cc` passes them.
//!
//! Debug info stays at full detail: line-tables-only loses `frame variable`, and skipping `LiveDebugValues` has no per-function switch and loses locations in functions that fell back to `SelectionDAG`.
//!
//! ### Optimized builds
//!
//! No single optimizer pass dominates, and turning off vectorization, unrolling or function merging each moves it very little. The share of each pass, and what in the IR costs, is in where LLVM spends its time. What helps is doing less work and using idle cores:
//!
//! - **Dead code is not lowered.** A split build lowers only what the entry points reach (`partition::classify`); code only compile-time execution ran is skipped.
//! - **Failure code is built without optimization.** Procedures with the `@Cold` note (`assert_helper`, the default assertion handler) and the check reporter, and what only they reach, form a module written at `-O0`.
//! - **Optimized builds are split before the optimizer** into up to `MAX_OPT_UNITS` (8) modules of about `OPT_INSTS_PER_UNIT` (20,000) instructions, each optimized on its own thread (`partition.rs`, LLVM backend). `-codegen_units 1` or `-no_split` restores whole-program optimization.
//! - **Machine code is split finer.** One optimized module's code generation is split by size at 3,500 instructions.
//!
//! More modules compile faster but the programs run slower (measured on `jaison` and `jai-xml` from `benchmarks/runtime-projects`), and a larger import budget for each module did not recover it. So the two constants stay. Time inside the threaded build can't be had from `-time-passes` (a global lock); run `opt` and `llc` on a single-module `-emit_ir` file instead.
//!
//! ## Code generators
//!
//! Unoptimized builds can be written by LLVM, Cranelift (the default) or TPDE (TPDE backend). The TPDE backend page has the measurements with `bench compile --backends llvm,cranelift,tpde` (benchmarks).
//!
//! | Workload | Lines | Codegen s LLVM / Cranelift / TPDE | Build s LLVM / Cranelift / TPDE | Compiler instructions (M) LLVM / Cranelift / TPDE | Program run s LLVM / Cranelift / TPDE |
//! | --- | ---: | --- | --- | --- | --- |
//! | `hello` | 4 | 0.028 / 0.021 / 0.012 | 0.144 / 0.139 / 0.128 | 1344 / 1189 / 1065 | |
//! | `stdlib-imports` | 26 | 0.031 / 0.026 / 0.014 | 0.164 / 0.159 / 0.143 | 1585 / 1353 / 1208 | |
//! | `gen-10k` | 9,504 | 0.068 / 0.050 / 0.030 | 0.235 / 0.220 / 0.204 | 2741 / 2131 / 1707 | |
//! | `gen-60k` | 57,011 | 0.241 / 0.159 / 0.103 | 0.601 / 0.535 / 0.454 | 8331 / 6173 / 4163 | |
//! | `gen-300k` | 284,913 | 1.088 / 0.713 / 0.464 | 2.379 / 2.098 / 1.742 | 35092 / 25991 / 15986 | |
//! | `jails` (corpus) | 10,476 | 0.117 / 0.118 / 0.055 | 0.357 / 0.357 / 0.291 | 4326 / 4329 / 2380 | |
//! | `jaison-run` (corpus) | 1,733 | 0.050 / 0.033 / 0.023 | 0.195 / 0.174 / 0.164 | 1913 / 1558 / 1336 | 3.67 / 4.99 / 3.26 |
//! | `jai-xml-run` (corpus) | 1,404 | 0.034 / 0.028 / 0.017 | 0.169 / 0.164 / 0.154 | 1681 / 1416 / 1235 | 3.69 / 4.61 / 3.19 |
//! | `matrix` | 25 | 0.029 / 0.020 / 0.012 | 0.143 / 0.138 / 0.128 | 1356 / 1196 / 1069 | 0.54 / 0.86 / 0.36 |
//! | `nbody` | 31 | 0.028 / 0.021 / 0.012 | 0.143 / 0.138 / 0.128 | 1351 / 1191 / 1067 | 0.123 / 0.143 / 0.102 |
//!
//! TPDE's codegen is 0.41 to 0.50 of LLVM's and the whole build 0.73 to 0.91; its programs run in 0.67 to 0.89 of LLVM's `-O0` time. Cranelift's programs are the slowest (1.2 to 1.6 times LLVM's). With debug information on, TPDE's codegen is 0.29 to 0.40 of LLVM's, and on one thread 0.27 to 0.29.
//!
//! TPDE writes the object in a small fraction of the instructions LLVM's code generator runs, so building the LLVM module it reads is now its largest stage: about half its codegen work, the same as LLVM spends on it. On `gen-300k` the front end is most of TPDE's build. The TPDE backend page has the stage breakdown.
//!
//! ### Cranelift emit
//!
//! Where `-backend cranelift` spends instructions (callgrind, `-serial_parse -threads 1`, an executable build, so front end included):
//!
//! | Part | 20k synthetic (`benchgen.py --lines 20000 --seed 1`) | `#import "POSIX"` program |
//! | --- | ---: | ---: |
//! | Total | 2,026.7 M | 500.8 M |
//! | Cranelift's own compile (`Context::compile`; register allocation is 259 M of the synthetic's) | 955.0 M (47.1%) | 159.0 M (31.7%) |
//! | jaic's lowering to Cranelift (`function::lower`) | 266.7 M (13.2%) | 42.6 M (8.5%) |
//! | Object and debug information (`emit_objects`) | 72.3 M (3.6%) | 16.8 M (3.3%) |
//!
//! Inside jaic's part, the instructions are almost all in Cranelift's builder: `Cx::inst` is 169.3 M, of which `load` is 28.9 M for 32,405 calls, `iconst` 23.0 M for 32,510, `store` 20.7 M for 28,123 and `iadd` 12.0 M for 18,902, and their own bodies (`Cx::inst` 13.8 M, `lower` 12.8 M) are under 1.4% of the total. The flags are already the cheapest set (`opt_level` none, the single-pass register allocator). What jaic owns and could trim:
//!
//! - `NullChecks::new` is 45.7 M (2.3% of the synthetic), shared with the LLVM backend: one dataflow pass per function over eight per-value vectors. Not changed: it is one fixed cost per function, and none of its steps stands out (21.1 M self, 4.8 M in zeroed allocation).
//! - `MemFlagsSet::insert` hashes each load's and store's flags with the standard library's `RandomState`: 12.3 M for 77,328 inserts (0.6%). It is inside Cranelift's builder, which takes the flags by value.
//! - Declaring symbols (`Symbols::declare`) is 24.7 M, 7.6 M of it Cranelift's `declare_data`, and `format_inner` for names is 4.3 M.
//!
//! None of these is above 2.3%, and no change is made: the emit layer is thin, and the remaining cost is Cranelift's. The way to cut more is to hand it less to compile (fewer, smaller functions), which is front end and IR work.
//!
//! ### What the lowered IR holds
//!
//! Counted on the finished `ir::Program` of the 20k-line synthetic (`benchgen.py --lines 20000 --seed 1`, 20,281 lines): 1,288 functions, 12,997 blocks, 164,724 instructions (8.1 per source line) and 17,223 `Loc` markers. By kind: 33,082 loads, 33,040 integer constants, 28,668 stores, 15,362 binary operations, 14,795 slot addresses, 11,972 pointer additions, 8,495 conversions, 5,867 global addresses, 4,459 compares, 3,764 calls, 3,394 copies. `hello` and the POSIX program have the same shape, 23.3 k instructions each, because the library code they load is most of it. What was wasted, before the changes below:
//!
//! | Waste | Count on the synthetic |
//! | --- | ---: |
//! | Integer constants defined again in the same function | 16,394 of 33,040 |
//! | Loads right after a store to the same address | 3,443 of 33,082 |
//! | Loads right after another load of the same address | 1,921 |
//! | Blocks that only jump | 780 |
//! | Jumps to a block with one predecessor | 2,090 |
//! | Operations on constants only (foldable) | 867 |
//! | Pure results nothing reads | 234 |
//! | Slots that are only written | 1,084 of 15,176 |
//!
//! The written-only slots are named variables, which `ir::sink` leaves for the debugger, and the foldable operations and unread results are under 1% of the instructions, so they were left.
//!
//! What changed, as instructions of `-serial_parse -threads 1` (valgrind) for an executable build, before and after:
//!
//! | Program | Cranelift | LLVM |
//! | --- | --- | --- |
//! | hello | 379.95 M to 378.74 M (-0.32%) | 657.17 M to 655.12 M (-0.31%) |
//! | 20k synthetic | 2,033.32 M to 2,001.11 M (-1.59%) | 3,567.08 M to 3,522.41 M (-1.25%) |
//! | POSIX | 502.17 M to 500.16 M (-0.40%) | 780.80 M to 779.23 M (-0.20%) |
//!
//! - **A block defines each integer constant once** (`Builder::iconst`): a later request for the same class and value in the same block gets the first one. It remembers the last eight, so a lookup is a short scan, and it forgets them at a block change, since a block can be entered from elsewhere.
//! - **A load right after a store reuses the stored value** (`Builder::load`): when the store went to the same address with the same class, and nothing that can write memory (another store, a copy, a zeroing, a call, an intrinsic) came between. The slot is still written, so the debugger sees it.
//! - **The null-check analysis stops after one pass over a function without loops**: `NullChecks::new` walked the blocks a second time only to confirm the first, and so did its dominator step. It saves 5% of that function, 2.5 M instructions on the synthetic.
//!
//! The program the synthetic builds runs 1.2% fewer instructions with Cranelift (7.815 M to 7.722 M) and 1.4% with LLVM (5.883 M to 5.802 M), and prints the same checksum. The cost is on `-check`, which lowers bodies and gains nothing from smaller IR: +0.33% on hello (135.05 M to 135.50 M), +0.37% on the synthetic (579.70 M to 581.84 M) and +0.19% on POSIX, with 0.06% to 0.15% fewer allocated blocks. Not adopted: room for 32 values and four slots when a `Builder` is made, which raised blocks on all three programs (hello 92.8 k to 93.9 k) and moved instructions by less than 0.1% either way.
//!
//! Front-end allocation on the sema thread of the synthetic's `-check` (callgrind with a profile per thread) is 10.6% of its 391.8 M instructions, not 16 to 18%: `malloc` 4.7%, `realloc` 3.2%, `free` 2.7%. No site is above 0.15%: the largest are the `Vec` growth steps of `emit_call`, `entities_operand`, `check_proc_return`, `call_results` and `Builder::alloca` (each 0.1% to 0.15%), and `mark_defers` is 0.08%. Relocating a parsed file (`ast::relocate`) is 4.2 M instructions, 1.1% of the sema thread. None of these was changed.
//!
//! ## Measuring and changing
//!
//! - Measure with `jaic x.jai -exe out -timings_raw` on an idle machine, five or more warm runs, alternating the old and new compiler and comparing medians. `python3 tools/bench/main.py compile` runs corpus projects and `benchmarks/compile/` (benchmarks); `tools/bench/benchgen.py --lines 600000 --files 120 --seed 1` makes a large generated program.
//! - Profile sema on one thread with inlined frames: build with `CARGO_PROFILE_RELEASE_DEBUG=1`, record with `xcrun xctrace record --template 'Time Profiler' --launch -- jaic -check -serial_parse main.jai` and symbolicate with `atos -i` (`sample` misses part of a short run). Otherwise use samply.
//! - To change what the parse crawl follows, edit `Shared::collect` in `parse_ahead.rs`, and keep it a guess that never changes what sema loads. `parse_ahead::tests::relocated_parse_equals_serial_parse` checks bit-exactness.
//! - Compare `ISel` strategies with `llc -O0 -global-isel=0` on `-emit_ir` output.
//! - Runtime performance must not regress: compare `benchmarks/runtime` and `runtime-projects` binaries built by each compiler, interleaved, and check the allocation counts of `tools/bench/gate.py`.
//!
//! ## Flags
//!
//! - `-codegen_units N`, `-dev_verify_ir`, `JAIC_DSYM`: see LLVM backend and debug info.
//! - `-timings_raw`, `-serial_parse`, `-parse_threads N`.
//! - `jaic-cli` feature `mimalloc`.
//!
//! ## Requirements
//!
//! LLVM 23 through `inkwell`, and the system linker.

// What the compiler prints to stderr takes the build status line down first (`progress`).
macro_rules! eprintln {
    ($($arg:tt)*) => {{
        $crate::progress::before_output();
        ::std::eprintln!($($arg)*)
    }};
}

pub mod abi;
pub mod alloc_profile;
pub mod build;
pub mod builtin_keys;
pub mod c_runtime;
pub mod debugger;
pub mod doc_inserts;
pub mod few;
pub mod fiber;
pub mod fingerprint;
pub mod format_string;
pub mod generated;
pub mod ide;
pub mod int128;
pub mod int_arith;
pub mod interp;
pub mod interpolate;
pub mod interrupt;
pub mod ir;
pub mod lang_items;
pub mod layout;
pub mod meaning;
pub mod memory_limit;
pub mod parse_ahead;
pub mod platform;
pub mod pool;
pub mod priority;
pub mod procedures;
pub mod program_memory;
pub mod progress;
pub mod project;
pub mod record_build;
pub mod records;
pub mod sema;
pub mod service;
pub mod stack_trace;
pub mod stats;
pub mod suppress;
pub mod target;
pub mod test_expectations;
pub mod test_notes;
pub mod types;
pub mod wide_float;

// The front of the compiler lives in `jaic-syntax`; its modules and functions are re-exported at
// this crate's root, so the rest of the compiler (and every downstream crate) names them as before.
pub use jaic_syntax::*;
