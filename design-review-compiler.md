# Design review: compiler, backends and language server

Reviewed at commit `b4ba02d`. Scope: `crates/jaic`, `crates/jaic-syntax`, `jaic-llvm`, `jaic-direct`, `jaic-cranelift` and `crates/jai-language-server`, plus `jailint` where the language server runs it. No code was changed. Prototypes were built in a scratch copy.

## Summary

The five to act on, best value for the effort first:

1. **The editor's quick lint pass does the slow pass's work and throws away its results** (B1). After every edit, a pass that needs no lifetime data rebuilds the lifetime tables of the whole program on the editor's main loop. It then overwrites the findings the full pass kept, so the reuse added on 1 December never happens in the editor. A small prototype cuts that pass by 95% of its instructions, and reuse goes from 0 of 3 edits to 3 of 3.
2. **Number tables go through the whole expression machinery, one element at a time** (B2). The Unicode tables alone are about a quarter of checking `ui-gallery`. A 28-line prototype cuts 17.5% of the instructions of a cold check and 23% of a warm one.
3. **How C arguments are placed is worked out separately in each backend and in the interpreter, and they disagree** (A1). Two wrong results are reproduced: LLVM on arm64 Linux, and interpreter callbacks on x86-64.
4. **In a cross build, a comment can change which machine `#run` describes** (A2). The choice is made by searching the program's text for words, and failure to use the host silently means the target.
5. **The direct backend drops options and has its own idea of some operations** (A3). It builds without the `.ll` and `.bc` files a metaprogram asked for and says nothing. Settle this before it becomes the default.

**Do first: B1.** It is a few lines, it is proven, and every keystroke gets the benefit. B2 is next, for the same reasons. Then A3, because the change of default backend puts a date on it. A1 is the first of the larger designs to start.

The largest source of bugs is not in the five because it is a long job: the editor's facts are kept, taken back and moved by hand-written lists (A4). It accounts for most of the 40 or so `fix(jailsp)` commits since 20 December. Its first step is small and worth doing now.

## How to read this

- **Ran** means I built it and saw it. **Read** means I followed the code but did not run it.
- Instruction counts are from callgrind, and memory from DHAT, on an optimized build with the system allocator. The program is `examples/ui-gallery` with `-check` unless said otherwise. "Generated program" is one 20,281-line file.
- "Live at peak" is heap memory in use at the highest point. The process itself is larger.

## A. What is wrong or duplicated

### A1. One plan for placing C arguments

**Now.** `crates/jaic/src/abi/plan.rs` decides the *class* of each argument once, and everyone uses it. Which register or stack slot it then gets is decided again in each of these places:

- `crates/jaic-direct/src/abi/{sysv,win64,aapcs64,wasm}.rs` (1,148 lines)
- interpreter calls: `crates/jaic/src/interp/native.rs:559-690` and `:975-1040`, `native/windows/x64.rs`
- interpreter callbacks: `native/callbacks.rs:524-590` and `:655-712`, `native/callbacks/win64.rs`
- LLVM: `crates/jaic-llvm/src/lower/types.rs:215-222`, which chooses the types LLVM places

**How it got here.** The interpreter and LLVM came first and shared classification. The direct backend had to do its own placement and did it completely. Nobody went back.

**Harm.** Two wrong results.

- **Ran.** An x86-64 Linux callback taking seven `s64` and then a 32-byte struct aligned to 16. The interpreter reads garbage. LLVM, direct and Cranelift read `111222333`. The `ByVal` arm at `native/callbacks.rs:706-711` never aligns the stack position.
- **Ran.** `take(s64, <16-byte struct aligned to 16>)` on arm64 Linux. LLVM gets `@take(i64, [2 x i64])` and uses `x1, x2`. Clang uses `x2, x3`. The ABI says an argument aligned to 16 starts at an even register, so clang is right. The direct backend has this rule (`aapcs64.rs:336-339`) and our LLVM lowering does not. This is wrong code in ordinary builds.
- Earlier fixes came in pairs for the same reason: `e09a4adc3`, `2d4d3031c`, `8f953abe9`.

**Better.** Move the direct backend's placement types into `jaic::abi`. The interpreter's calls and callbacks read the same plan: one stores into registers, the other loads from them. LLVM keeps doing its own placement but takes the right type from the plan (`i128` for the arm64 case, as clang does).

**Deleted.** The interpreter's register and stack counting in four files, and its private `Plan` (`native/plan.rs:43`).

**Steps.** Each leaves the tree working.

1. Add structs aligned to 16, after an odd number of integers and after the registers run out, to `tests/compiler/native/c-aggregate-abi/generate.py`.
2. Fix the two bugs in place.
3. Move the direct types into `jaic::abi` with no change in behaviour.
4. Switch interpreter calls, then callbacks, one platform at a time.

**Size and risk.** Medium. The risk is Windows and Apple, which I could not run.

**How sure.** Certain of both bugs. Fairly sure of the design. It would be wrong if the interpreter's hand-written call stubs cannot follow a plan made for generated code. Not run: struct-of-floats on the stack on Apple arm64, where `native.rs:985-998` and `aapcs64.rs:258-264` look different.

### A2. Cross builds: choose the `#run` machine by one rule

**Now.** In a cross build, jaic makes a second compiler for the host, and a plain `#run` runs there. `crates/jaic/src/sema/host_twin.rs` decides when it may not:

- `runs_need_target` (`:430-448`) searches every loaded file for the text `#no_reset`, and the text of the run for five procedure names (`:123`).
- Several scope comparisons can refuse (`map_scope_to_twin` `:725`, `references_agree` `:777`).
- After one kind of failure the second compiler is dropped, and every later run uses the target (`:405`).
- The editor never uses it (`:270`).

`#run,host` is a third path, in `host_run.rs`.

**How it got here.** `2f555fed1` made the host the default for plain `#run`. Then `cd0129258`, `2fd6624d2`, `0e663d673`, `e90a99b43` and `6b6567bba` corrected it one case at a time.

**Harm.** **Ran:** a program that prints `OS` from a plain `#run`, checked with `-os windows`, says "linux". Add only the comment `// this program has no #no_reset global` and it says "windows". The editor always shows the "windows" reading, so it can disagree with the build. Nothing tells the user which machine was used.

**Better.** Choose one rule and make it visible. I recommend: a plain `#run` describes the target, and `#run,host` describes the host. The `docs/spec/` pages describe `#run,host` as the way to ask for the host (`modules/targets.md`, `compile-time/directives-run.md:79`). If a plain `#run` needs something only the host has, such as a native library, it should be an error that says to write `#run,host`. If you prefer the host as the default, the same rule applies the other way: a run that needs target state is an error, decided from resolved names and never from text.

**Deleted.** The text search, the fallbacks, and most of `host_twin.rs` (852 lines). `host_import.rs` (618) depends on what `#run,host` still needs.

**Steps.**

1. Warn when a run falls back, naming the machine used.
2. Replace the text search with a check on the resolved declarations.
3. Choose the rule, turn fallbacks into errors, delete the rest.

**Size and risk.** Medium. The risk is build programs that rely on today's default. The rule is a language decision and is yours.

**How sure.** Certain of the behaviour. The recommendation would be wrong if many real cross builds need host libraries in plain `#run`s.

### A3. One contract for backends, before direct is the default

**Now.** Two things every backend must agree on are written per backend.

*Options.* Cranelift refuses what it cannot do (`crates/jaic-cranelift/src/lib.rs:590`), and the driver then uses LLVM (`crates/jaic-cli/src/backend/native.rs:47-58`). Direct checks fewer options (`crates/jaic-direct/src/check.rs:85-111`) and has no fallback (`native.rs:46`).

*Operations.* The IR says `BoundsCheck` traps unless `0 <= index < count`, as signed numbers (`crates/jaic/src/ir/insts.rs:175`). The interpreter and direct on arm64 do that. Direct on x86-64, wasm and LLVM compare unsigned (`x64/intrinsics.rs:164-169`, `wasm/lower/intrinsics.rs:115-121`, `jaic-llvm/src/lower/intrinsics.rs:414-419`).

**How it got here.** Each backend was written against the one before it. The IR's comments are the only shared statement.

**Harm.**

- **Ran:** a metaprogram sets `output_llvm_ir` and `output_bitcode`. The Cranelift build writes both files. The direct build writes neither and prints nothing. The LLVM passes, frame pointer and red zone options are also not checked (read).
- **Ran:** a view with a count of -1, read at index 0. The interpreter traps. LLVM, Cranelift and direct on x86-64 read memory.
- **Read:** direct on arm64 copies with `memcpy` where the others use `memmove`. Its check stubs start at file 0 (`a64/checks.rs:99`) where the others use the function's file. The check code is written twice, for arm64 and x86-64.

**Better.** Put one function beside `Codegen` in `crates/jaic-native/src/options.rs`. It takes the options apart field by field, so a new option does not compile until someone says what each backend does with it. A backend answers "yes", "ignored, because", or "no", and "no" always means the same fallback or the same error. For operations, add one table of edge cases that runs on the interpreter and every backend. Move the failed-check code that is not machine-specific into `crates/jaic-direct/src/func/`.

**Deleted.** Two `check_options` functions and one of the two check drivers.

**Steps.** (1) Make direct refuse the missing options. (2) Add the shared function. (3) Add the table, and fix what it finds. (4) Merge the check drivers.

**Size and risk.** Step 1 is under an hour. All of it is small to medium, with low risk.

**How sure.** Certain. The unsigned compare may be the version you want, since it is one instruction. Then change the IR's words and the interpreter. What matters is having one answer.

### A4. The editor's facts: an owner tree and one list of tables

**Now.** `IdeFacts` holds what the editor knows, in 91 fields. When a body is edited in place, three hand-written lists must each name the right fields:

- `retract` (`crates/jaic/src/ide/facts.rs:1040`), about 45 calls, takes facts back.
- `rebase` (`facts.rs:1138`), 46 fields, plus about 29 more places in `ide/rebase.rs:636-1050` and `sema/`, moves spans.
- The digest in `ide/verify.rs` compares an edited compile with a fresh one in debug builds.

A field missing from a list is not an error. The debug check only sees tables it was told about. One match in the rebase ends in `_ => {}` (`rebase.rs:456`). The owner of a fact is one of 11 flat kinds (`ide/owned.rs:19`) with no parent, so what belongs under a declaration is found by comparing spans.

**How it got here.** Facts were first recorded for a compile that was thrown away. In-place edits then needed to undo and move them, one table at a time.

**Harm.** This is the busiest place for fixes.

- Facts not taken back: `81215a366`, `fbd5a3a1d`, `e2cb730ea`, `46773b9a4`, `a275581c3`, `4681da90b`, `6397e61a7`.
- Wrong owner: `faee979b2`, `c8d342382`, `418e2c311`, `9242a5d47`.
- Spans not moved: `984ffcad8`, `26eb4517f`.
- **Ran, still wrong today:** "never returns" is a conclusion about the whole program, but it is stored under `Owner::Audit` (`ide/audit.rs:344`) and no edit takes it back. Edit a procedure so that it no longer calls `exit`, and the line after its call stays faded. A fresh server on the same text shows no fade.

**Better.** Editing in place is the right direction. It lacks a model:

1. *One list.* `retract`, `rebase` and the digest take `IdeFacts` apart field by field, with no `..`. A new table then does not compile until all three handle it.
2. *An owner tree.* Each owner has a parent: body, signature, declaration, file. An edit retires one owner and everything under it. Whole-program conclusions live outside this store and are worked out again when the program's version changes.
3. *Spans relative to their declaration.* A move then changes one number per declaration, and rebasing goes away.

**Deleted.** After step 2, most of the hand-written calls and span searches. After step 3, most of `rebase.rs` (1,206 lines) and the unsafe relocator it uses.

**Size and risk.** Step 1 is about a day with no change in behaviour. Step 2 is medium. Step 3 is large and touches `Span`, so do it only if fixes keep coming after step 2. Do not do step 3 for speed: moving spans was about 2 ms of a 50 ms edit, a rough guide only.

**How sure.** Very sure of the cause and of step 1. Less sure step 3 is needed.

### A5. One walker for "can control get past here"

**Now.** Three walkers answer this: `crates/jaic/src/sema/reachability.rs`, `sema/flow.rs:19` and `ide/never_returns.rs:110`.

**Harm.** **Ran:** a complete `switch` whose last case ends in `#through`, followed by a print. The program prints. The editor marks the print as unreachable code. `walk_switch` (`reachability.rs:350-364`) sets `falls_in` for the last case and never reads it after the loop. `never_returns.rs` handles this case. `eb8253c57` fixed a different switch case in only one of the three.

**Better.** One walker that returns whether a statement completes, breaks or returns. It takes two parameters: which calls never return, and whether to report. The three users become short callers.

**Size and risk.** The bug is a one-line fix. The merge is small to medium, and removes perhaps 300 of 743 lines. Risk is low if the existing tests of all three run against it.

**How sure.** Certain of the bug. The merge would be wrong if the three need different answers on purpose. I found no comment saying so.

### A6. The language server has too many routes from an edit to an answer

**Now.** An edit can take about seven routes: a parse only, a body replaced, a declaration replaced, a whole compile, a trial text for completion put into the kept compile (`session/completion.rs:251-304`), an older compile answering meanwhile, or a wait for lints. Kept answers have their own validity rules, and some depend on whether lints have "settled" the compile yet (`semantic/queries.rs:178-180`, `lints.rs:316-323`). Paths are under `crates/jai-language-server/src`.

**Harm.** B1 is one result: a new route quietly broke an older one. Moving through states is also where `407cd4225` and `d50eb8459` came from. I have no single bug to show for the general point.

**Better.** Give each kept program one version number. Every kept answer records the versions it read. Settling then becomes a detail inside the compile, not a state the session must ask about. Put completion's trial text into a throwaway check of one body.

**Size and risk.** Large, with medium risk. Do A4 steps 1 and 2 first, because they remove the reason for most of the states.

**How sure.** Moderately. This is from reading.

## B. Designs that would be faster or lighter

### What limits each of the four flows

| Flow | Measured | What limits it now | What would change it |
| --- | --- | --- | --- |
| Cold check | 1,617 M instructions, 87.3 MB live at peak | Parsing is 29%; number tables are about a quarter across parsing and checking; the tree is half the memory | B2, B3 |
| Warm check with the module cache | 1,214 M instructions (75% of cold), 80.9 MB | Every library file is parsed again (39%), and tables are worked out again (12.5%) | B2 now; the stubs work already under way for the rest |
| One keystroke in a body | 57 M instructions on average in the quick lint pass, on the main loop | Whole-program lifetime tables | B1 |
| One edit of a constant | 3 whole compiles for 3 edits; memory 308 to 381 MB | It falls back, with reason `syntax`, and two programs are alive at once | In-place declarations, under way; A4 makes it safe |
| Heavy `#run` | 1,367 M instructions for a run of 1.8 million steps | The interpreter loop itself | The dispatch work already under way |

### B1. Say what each lint pass needs

**Now.** Two passes run after an edit, and both go through `lint_file` (`crates/jailint/src/lib.rs:293`). The quick one, `meaning_only`, runs only the compiler's own rules, straight away, on the editor's main loop (`compile_stage_lints`, `crates/jai-language-server/src/lints.rs:267`). The full one runs all 70 `jailint` rules later, on a worker.

The flag only empties the list of rules (`lib.rs:325`). The rest of the function still runs:

- `run.summary_changes(c)` (`lib.rs:551`) builds the lifetime summaries of the whole program. No rule in this pass reads them.
- `take_findings` removes what the full pass kept, and `keep_findings` stores an empty set under a key with no rules. When the full pass comes, the keys differ (`reuse.rs:146`) and nothing is reused.

**How it got here.** `5f746ede8` (1 December) added the reuse. `6155a98af` (16 December) added the quick pass on top. The test `a_body_edit_reuses_the_lints_of_the_other_procedures` still passes because it asks for diagnostics directly and never runs the quick pass.

**Harm.** **Ran**, `ui-gallery`, opening the file and three edits inside `main`:

| | Now | Prototype |
| --- | --- | --- |
| Quick pass, 4 runs, on the main loop | 226.3 M instructions | 12.0 M |
| Full passes, 4 runs | 1,176.4 M | 1,252.0 M |
| All lint work | 1,402.7 M | 1,264.0 M |
| Full passes after an edit that reused findings | 0 of 3 | 3 of 3 |

The full passes cost a little more because they now do the table building themselves, off the main loop. Memory did not change.

**Better.** The prototype returns early for the quick pass. The real fix is for a pass to say what it needs, as the compiler's own rules already do with `Needs`. The summaries, the kept findings and the full rules belong to the full pass only, and the quick pass is a separate function that cannot reach them. Then look at the 87% of lint work that is still lifetime summaries: `Universe::build` (`rules/lifetime_summary/program.rs:504`) is rebuilt for the whole program when one body moves.

**Deleted.** The `meaning_only` flag.

**Size and risk.** Under a day, low risk. Add a test that edits through the editor's own route and checks `statements_reused()`.

**How sure.** Certain.

### B2. Number tables as one node

**Now.** `stdlib/Extensions/Unicode/*_data.jai` holds about 170,000 numbers. Each becomes a 56-byte `Expr` (`parse_elements`, `crates/jaic-syntax/src/parser/expr.rs:603`). Each is then checked, converted, stored in a temporary list and written with `write_value` (`check_array_literal`, `crates/jaic/src/sema/structs/literals.rs:409`). The module cache does not keep the result, so a warm build does it all again.

**How it got here.** It is the general path, and it is right for general elements. The tables arrived later.

**Harm.** `parse_elements` is 11% of a cold check and `check_array_literal` 14%. In a warm check they are 15% and 13%. The elements are 14.9 MB of the 87.3 MB live at peak. Every program that imports the UI, text or fonts pays this.

**Better.** Two steps.

1. *Check.* When the element type is a known integer and every element is a literal that fits, write the bytes directly. **Ran:** 28 lines.

   | | Now | Prototype |
   | --- | --- | --- |
   | Cold check | 1,615 M instructions | 1,332 M (-17.5%) |
   | Warm check | 1,209 M | 930 M (-23.1%) |
   | Bytes allocated, cold | 253.3 MB | 234.6 MB |
   | Live at peak | 87.3 MB | 87.3 MB |

   `ui-gallery` gave the same output, and a small test of tables with large, negative and mixed values printed the same.

2. *Parse.* Give a run of plain number literals one node: a packed list of values, and a position for each. Estimate: 170,000 x (8 bytes of value + 4 of position) = 2.0 MB, against 14.9 MB now. That saves about 13 MB, or 15% of the peak. I did not estimate the instructions saved.

**Cost in complexity.** Step 1 is one local shortcut. It must skip the editor's per-element facts or record them, so limit it to elements that carry none. Step 2 adds a form of `ArrayLit` that about 25 matches must handle. An accessor that yields elements hides it from most of them.

**Size and risk.** Step 1 is an hour or two, low risk. Step 2 is a few days, medium risk.

**How sure.** Certain of step 1. If the module cache later keeps the bytes of checked constants, the warm gain moves there, but the cold gain stays.

### B3. Do not keep spare room in the tree

**Now.** The parser grows each list with `push` and keeps it. Rust's first growth makes room for four. One call argument is 88 bytes, so a call with one argument holds 352. The tree is 44.5 of the 87.3 MB live at peak, and 17.3 of 46.9 MB for the generated program. The language server keeps the tree of each program it holds.

**Better.** Collect items on one stack shared by the whole parse, then copy the finished list out at its exact size. **Ran**, with the simpler `shrink_to_fit` on arguments, parameters, elements, statements and declared names (5 lines):

| Live at peak | Now | Exact lists |
| --- | --- | --- |
| `ui-gallery` | 87.3 MB | 75.5 MB (-13.6%) |
| Generated program | 46.9 MB | 43.6 MB (-6.9%) |

That simple form costs 1.9% more instructions, because each list is allocated twice. A shared stack allocates once, so it should cost nothing or gain a little. I did not measure that. Separately, `Decl::names` is a list that almost always holds one name. Storing one name in place would remove most of its 28,500 allocations, 3.3% of the total.

**Cost in complexity.** Low. One helper in the parser.

**Size and risk.** About a day, low risk. It overlaps B2 step 2 by about 5 MB. Together I estimate about 68 MB, from 87.3.

**How sure.** Certain of the memory.

### B4. Stop copying argument trees when checking calls

**Now.** `CallArg` owns its expression, so checking a call copies each argument's whole tree (`crates/jaic/src/sema/calls/precheck.rs:217`). A nested call is copied again at each level. More copies are in `calls/cost.rs`, `builtins.rs` and `baking.rs`.

**Harm.** All tree copies together are 9.0% of allocations in `ui-gallery` (77,000 of 859,000) and 9.3% in the generated program. They are only 2.2% and 2.5% of the bytes, and about 2% of the peak or less.

**Better.** `CallArg` borrows the expression. The few places that make a new expression keep it in a list that outlives the call.

**Size and risk.** Medium. Lifetimes will spread through about ten files under `calls/`. The gain is a few percent of instructions at most, so do it when that code is open for another reason.

**How sure.** Sure of the counts. I also expected checking an argument twice to be costly. It is not: `check_expr_no_emit` is 1.1% of allocations. Do not restructure for that.

### B5. A flat tree (not now)

A tree of small fixed-size nodes in one array, holding token numbers instead of pointers and spans, would shrink what is left after B2 and B3 (about 25 MB in `ui-gallery`). At a guess it would halve it: 12 MB. It would also give relative spans almost free. But every match on the tree in the compiler, linter, formatter and language server would change. B2 and B3 get more, for a small part of the work. Look again only if A4 step 3 goes ahead.

## C. Small clear wins

- `reachability.rs:350-364`: read `falls_in` after the last case. One line, fixes A5's bug.
- `jaic-direct/src/check.rs:85`: refuse the LLVM output, pass, frame pointer and red zone options. A few lines, fixes the silent part of A3.
- `sema/options_access.rs` (311 lines) records which options each module read. Only the `-cache_stats` report uses it. The real cache key is a separate hand-written list (`sema/unit_cache/import.rs:98-140`) that nothing checks for completeness. It leaves out `package_imports`, which `options_access.rs` says is "recorded as probes". I found no wrong cache hit. Build the key from the exhaustive list in `options_access.rs` and delete the recording. This is advice for the cache work under way.
- Written and never read: `operator_homes` (`ide/facts.rs:287`, `:859`, and its callers).
- Never called: `OwnedSet::iter_in` (`ide/owned.rs:982`), `ide_bodies_looking_up` (`ide/declarations/lookups.rs:41`) and `ide_callee_class` (`ide/meta.rs:261`).
- Never made: `Gap::DynamicAlloca` (`ir/legalize.rs:65`).
- Used only by tests: `ide_declaration_containing`, `marked_counts`, `expansion_count`.
- `sema/calls/mod.rs:795`: a parameter thrown away with `let _ = expected;`. Remove it.
- `crates/jai-language-server/src/session/documents.rs:241`: the comment says this is the one copy of the text. `:193` has already copied it, and a body edit copies it again (`semantic/cache/body_edit.rs:200`). That is three copies of the file per keystroke. Fix the code or the comment.
- `docs/maintainers/compiler/architecture.md` leaves `jaic-direct` out of its crate table.
- The list of 128-bit integer operations that need a helper is in about six places (`ir/legalize.rs:235`, `sema/wide.rs:51`, and one per backend). No harm yet. Make it a method on the operation when Cranelift goes.

## D. Work already under way: is the direction right?

- **Direct as the default:** yes, after A3 step 1.
- **Editing declarations in place:** yes, but it adds to A4's hand-written lists. Do A4 step 1 first.
- **Cache keys and stubs:** yes. A warm check still spends 39% of its instructions parsing, so stubs are the right target. Store the bytes of checked constants too.
- **Interpreter dispatch:** yes. A loop-heavy `#run` spends most of its instructions there.
- **Lints lexing files again:** worth little on its own. Lexing was 2.2 M of 1,402 M instructions of lint work. B1 matters far more.

## E. Checked and dropped

- Integer arithmetic is in one place (`int_arith.rs`), and the module cache's store is well designed.
- Moving spans on every edit is not a speed problem.
- Checking arguments twice to learn a type is not a speed problem.
- I suspected that go-to-definition goes stale after an edit above an `#insert`. It did not when I tried it.

## F. Not reached

- Windows, macOS, wasm and arm64 were read, not run, apart from the one arm64 case in A1.
- TPDE was not built.
- The cost of code generation and linking. The cold numbers here are for checking only.
- Debug information, `jaic-codeview` and `jaic-debug`.
- The build message system beyond its options, and the type-info tables.
- Most of the language server's features: refactoring, rename, formatting and completion ranking.
- In the generated program, an edit inside `count_table_14`'s body caused a whole compile (reason `syntax`), while an edit in `fclamp` did not. I did not find out why. It is worth a look by whoever has in-place edits.
