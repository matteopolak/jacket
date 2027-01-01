# jailint (Jai linter)

`jailint` reports mistakes and unidiomatic code in Jai programs, and fixes the ones it safely can. Its rules run on the program after `jaic` has type-checked it, so each one knows the type of every expression and what every name refers to, and `jailsp` shows the same findings in editors with quick fixes. The rules about unused and unreachable code (`unused_variable`, `unused_parameter`, `unused_import`, `unused_private_declaration`, `unused_note`, `unused_result`, `unreachable_declaration`, `unknown_allow` and `unused_suppression`) belong to `jaic` itself, so `jaic -check` reports them with the same levels, flags and comments, and the editor shows them as soon as the compile is in.

## Linting your code

```sh
jacket lint src/                  # lint every .jai file under src/
jacket lint main.jai --fix        # apply the safe fixes
jacket lint -D warnings stdlib    # fail on any finding (CI)
jacket lint --list                # rules and default levels
```

`jacket lint` runs `jailint` with the same arguments ([jacket](jacket.md)). Every flag is in the [command-line reference](../reference/tools.md#linting). The flag table leaves out a few details:

- `-A`, `-W` and `-D` take a rule or a category. `-D warnings` denies all warnings.
- The compiler's own warnings in the linted files (`warning[cast-shift-precedence]`, as `jacket check` prints them) are reported with the findings.
  - Their codes, and `compiler` for every compiler warning, take levels wherever a rule does: `-A` / `-W` / `-D`, `[lint.rules]` and `[[lint.overrides]]`.
  - `// jailint: allow(...)`, `allow-file(...)` and `@jailint_allow(...)` silence them too, by code or category (`allow(deprecated_use)`).
  - `deprecated-use` and `unreachable-statements` are now `deprecated_use` and `unreachable_statements`; the old names still work in settings, flags and comments.
  - `jaic` reads the same `[lint]` levels from the nearest `jacket.toml`, so `jaic`, `jacket build` and the language server show the same warnings. A rule only `jailint` runs can be named there and on the `jaic` command line; `jaic` ignores it.
  - `-D warnings` denies them too.
  - `--fix` applies the suggestions the compiler marks as safe.
- `--compile-time-budget` and `--check-time-limit` cap compile-time code per program. They exist only on the command line, so a project cannot raise them.
- `-os`, `-cpu` and `-target` select real compiler options. They do not rewrite OS and CPU constants, and the linter does not check linker or SDK availability.

Exit status:

| Status | Meaning |
| --- | --- |
| 0 | clean |
| 1 | a denied finding, or a program that did not compile fully |
| 2 | usage or configuration error |

A program that did not compile fully is reported on standard error as `warning[lint-incomplete]`. `--allow-incomplete` stops it from setting status 1 and prints one line for all such programs. `-v` lists them instead.

## Choosing what to lint

With no paths, `jailint` and `jacket lint` lint the current project. They take the nearest `[project] entry` list, or the first inferred entry that exists: `build.jai`, `first.jai`, `main.jai`, `src/main.jai`, `module.jai`. The build metaprogram supplies each child workspace's source and module parameters, and only project sources that those checks visited are linted. Without a project entry, the default is a recursive scan.

```sh
jacket lint                 # current project's compiled inclusion graph
jailint .                   # scan the directory as independent roots
jailint --context first.jai src/draw.jai  # one file in its build context
```

A file passed on its own is linted inside what loads it, the first of these that applies:

1. The module whose folder holds it.
2. A module of the same import folder that `#load`s it from outside its folder. `stdlib/internal/android-toolchain/x.jai` is linted as part of `Android/Toolchain`.
3. A nearby program that loads it.
4. A program of its own.

The pre-commit hook lints staged files this way.

A file whose `// test:` notes leave out the system linted for (`only(.LINUX)` under `-os windows`) is compiled for the nearest system they allow. The unit test files of a `tests/` folder that run on a system are one program there, as in [`jacket test`](jacket-test.md), so a file restricted to another system does not change how its neighbours are linted. A file several programs compile is reported from one compiled for the system asked for.

`--context <program>` checks a module inside a real enclosing program, so module parameters are real. It reports only the requested paths.

`--library` with `--context` judges the requested files as library code for `unreachable_declaration`. Give a program that imports the whole library as the context and the library's private folder as the path: a declaration is reported unless a file the compile loaded outside the requested ones uses it, or a name in a file of the standard library folder that the compile did not load spells it. What the files of a module outside `internal` export is that module's API and is never reported.

```sh
jailint --library -W unreachable_declaration --context all_modules.jai stdlib/internal
```

`--manifest <file>` writes JSON that lists each compiler context, `unvisited_files` (target-inactive conditional loads) and incomplete roots. A file seen only in an incomplete context is not covered. Run one invocation per target and merge the manifests:

```sh
jacket lint -os windows --manifest target/windows-lint.json -D warnings path/to/module
```

## Configuring lints

Settings live in the `[lint]` table of `jacket.toml`, which `jailint` finds by walking up from the first path unless you give `--config`. Files under other listed roots use their own nearest one, and `-A`, `-W` and `-D` override the file. An unknown setting, rule or level is an error, so a typo can't leave a rule on.

```toml
[lint]
exclude = ["tests/corpus/negative/**", "generated/**"]   # patterns relative to this file
max-nesting = 6                                          # blocks `excessive_nesting` allows
max-complexity = 25                                      # score `cognitive_complexity` allows
max-arguments = 7                                        # parameters `too_many_arguments` allows
max-bools = 3                                            # `bool` parameters `excessive_bools` allows
max-stack-array-bytes = 65536                            # bytes a local array may take
magic-number-allow = [60, 24]                            # numbers `magic_number` accepts
magic-number-min = 3                                     # whole numbers below this are fine
magic-number-in-tests = false                            # also check the bodies of `@test` and `@bench` procedures

[lint.rules]
excessive_nesting = "warn"
float_equality = "warn"
unused_parameter = "allow"

[lint.freestanding]
max-frame-bytes = 1024                                   # bytes of locals `freestanding` allows a procedure

[[lint.overrides]]                                       # levels for some paths only
paths = ["tests/**"]
rules = { float_equality = "allow", magic_number = "allow" }
```

The last override naming a rule or its category beats `[lint.rules]`, and command-line flags beat both. Other settings can't vary by path.

### Portability settings

`[lint.portability]` tells `platform_leak` which code must build everywhere, and `unportable_asm` which CPUs it is built for. A file is checked for a system or CPU unless one of these leaves it out:

- the most specific `platforms` glob that matches the file;
- a `// jailint: platforms(linux, macos)` comment before the file's first line of code;
- for `unportable_asm`, a test header that limits the file's CPU, such as `// test: only(.X64)`.

A list may name CPUs (`x64`, `arm64`, `wasm32`) beside systems. One that names no CPU means every CPU, and one that names only CPUs means every system.

```toml
[lint.portability]
targets = ["linux", "macos", "windows"]                  # the default
cpus = ["x64", "arm64"]                                  # the default
portable = ["stdlib/**"]                                 # patterns that must build on every target

[lint.portability.platforms]                             # files limited to some systems
"stdlib/POSIX/**" = ["linux", "macos"]
"stdlib/Windows/**" = ["windows"]
"stdlib/Android/**" = []                                 # none of the three
```

### Path patterns

- `*` and `?` stay within a path component.
- `**` crosses components.
- `[abc]`, `[a-z]` and `[!abc]` match one character.
- `{a,b}` alternates.
- `\` escapes.

A malformed pattern is a configuration error.

`exclude` applies to the files found by walking a folder. A file named on the command line is always checked. Walking a folder also skips what git ignores (`.gitignore`, `.git/info/exclude`, your global ignore file), such as build output and downloaded sources, and reads only tracked files and untracked files that are not ignored. A path that is not valid UTF-8 is an error; `exclude` leaves it out. Outside a git work tree it walks every folder that is not hidden. Inside one it needs `git`: without it the walk stops with an error, and naming the files avoids it.

The repository's own `jacket.toml` excludes negative compiler cases, lint `bad` cases and fuzzer seeds. CI runs `just lint` over `stdlib examples tools jaifmt tests benchmarks`. Deliberate findings in tests carry an `allow` with the reason.

## Suppressing findings

```jai
// jailint: allow(unused_variable)        covers the next line with code
x := compute(); // jailint: allow(all)     after code: its own line
// jailint: allow-file(float_equality)     whole file

callback :: (event: int, data: *void) {
    print("%\n", event);
} @jailint_allow(unused_parameter)        // after a declaration: all of it
```

Only line comments are read: `unknown_allow` reports a `/* jailint: ... */` block comment. Rules are separated by commas, `all` means every rule, and a `_` prefix marks an unused variable or parameter as intended. `unknown_allow` reports a name that isn't a rule, and `unused_suppression` a suppression that silences nothing.

## Declaration notes

Several rules decide what a call means from a note on the procedure's declaration, never from its name. Write the note after the body (`} @UseResult`). For a declaration without a body, write it after the semicolon. A call counts only when every procedure the callee resolved to carries the note. The library's `Basic`, `String` and `Math` procedures are annotated where they are declared (`stdlib/internal/`).

```jai
shout :: (s: string) -> string {
    return to_upper_copy(s);
} @UseResult
```

To change what a rule recognises, annotate the declaration. The linter has no name lists.

| Note | Rule | Meaning |
| --- | --- | --- |
| `@UseResult` | `unused_result` | calling it as a statement is a mistake |
| `@ReturnsSmaller`, `@ReturnsLarger` | `min_max` | returns the smaller or larger of two arguments (bodiless only) |
| `@RemovesFromArray` | `remove_in_for`, lifetime rules | removes elements; `(ordered,1)`/`(unordered,1)` name the index argument, `(last)` pops |
| `@GrowsArray` | `pointer_into_resizable` | may reallocate the resizable array its first argument points to |
| `@AddsToArray` | `useless_resizable` | adds one element to that array |
| `@FreesArgument` | `defer_in_loop`, lifetime rules | an argument's memory is gone after the call (the first, or `@FreesArgument(1)`), whatever it points to (bodiless only: a body that frees the argument or what it owns says it already) |
| `@MaybeFreesArgument` | lifetime rules | like `@FreesArgument` for a release that can fail and leave the resource live (`munmap`, `VirtualFree`); the argument is released on some paths, not every one (bodiless only) |
| `@Allocates` | `leaked_allocation`, `leaked_temporary` | the result is newly allocated and the caller owns it (bodiless only) |
| `@TakesByteCount` | `element_count_as_bytes` | the last argument is a byte count |
| `@Locks`, `@Unlocks` | `unpaired_lock` | takes or gives back the lock its first argument names |
| `@AssertsArgument` | `assert_constant` | stops the program unless its first argument is true |
| `@WritesOutput` | `print_in_module` | writes to standard output or error (bodiless only) |
| `@Exits` | `exit_in_module` | ends the process (bodiless only) |
| `@PrintLike`, `@FormatsToString` | `leaked_temporary`, `useless_format`, `format_push_string` | first string argument is a format string; the latter returns the text |
| `@AppendsString` | `format_push_string` | adds its second argument to the builder in its first |
| `@TempAllocates` | `temp_storage_escape` | the result lives in temporary storage, where the body can't show it |
| `@Opens` | `unclosed_resource` | acquires a resource the caller must give back; a procedure that frees its argument (see `@FreesArgument`) gives it back |

Notes marked "bodiless only" are read only on a declaration without a body, such as a `#foreign` one. The linter keeps no list of library or symbol names. A foreign `free`, `close`, `exit` or `printf` carries its note where it is declared, and a wrapper around it works out the rest from its body:

```jai
c_free :: (memory: *void) #foreign libc "free"; @FreesArgument
```

Otherwise the linter works the effect out from the checked body and the bodies it calls:

- A procedure that returns `alloc`'s result allocates.
- A procedure whose every path reaches `exit` exits.
- A macro that pushes a context or assigns into `context` changes it.
- `a < b` choosing between its two arguments makes a minimum or maximum.

A note on a procedure with a body is ignored for these effects, so the declaration and the body can't disagree.

### What a freeing body releases

A body that frees what a pointer argument owns releases that argument's contents. Examples are `free(h.name)`, `array_reset(*h.items)`, an allocator `.FREE` call on `h.storage`, or a call to another such procedure.

- The struct stays valid. Only the members freed on every path are gone, at any depth. Reading `h.count` or `h.inner.scroll` afterwards is fine. Reading `h.name` or `h.inner.data` (freed through `free(h.inner.data)`) is not.
- Passing the struct on to a procedure that reads only members that were not freed is fine. A procedure that reads the whole struct, or whose reads are unknown, uses the freed members.
- A second call frees the same storage again (`double_free`). A `defer` of the call in a loop runs every iteration (`defer_in_loop`).
- A procedure that writes over what it freed (`h.name = ""`, `h.* = .{}`) leaves the struct reusable, so later reads and repeated calls are quiet.
- Frees on only some paths, or of a temporary the procedure made itself, release nothing.

```jai
drop_label :: (r: *Registry) { free(r.label); }

p := New(Registry);
drop_label(p);
print("%\n", p.count);   // fine
print("%\n", p.label);   // use_after_free
```

Results are followed through struct fields. A string or array view whose `data` came from `tprint` or `alloc` is temporary or owned like the pointer itself. A global that briefly holds temporary storage is fine when every path clears it before temporary storage is reset or the procedure returns:

```jai
saved_text: string;

ok :: () {
    defer saved_text = "";
    saved_text = tprint("%", 1);  // cleared on every path: no finding
}
```

### Notes for lifetime effects

Most lifetime effects are inferred from bodies, so write these notes only for what a body can't say: foreign procedures, sorts and other "may" effects, and meaning a body hides. The [lifetime rules](#lifetime-rules) read them.

| Note | Meaning |
| --- | --- |
| `@MovesElements(insert,2)`, `(swap,i,j)`, `(reverse)`, `(sort)` | moves elements inside the array argument; pointers to moved slots now see other elements |
| `@SwapsArguments` | swaps what its two pointer arguments point to |
| `@RemovesElement(k)`, `@ResetsElements` | removes the entry with key argument `k`, or all entries (tables, pools) |
| `@BorrowsElement(c,k,r)`, `@ElementResult(c,k,r)` | the result (or result `r`) points at the entry for key `k` (or `unknown`) in container `c` |
| `@TemporaryStorageMark`, `@RestoresTemporaryStorage`, `@ResetsTemporaryStorage` | saves, restores or resets the temporary-storage watermark |
| `@NoLifetimeEffects` | a foreign or opaque procedure that frees, moves and keeps nothing it is given |
| `@ValidUntilNextCall` | the returned pointer dies at the next call of the same procedure |
| `@ReturnsStandardHandle` | returns the standard input, output or error handle its first argument names (bodiless only) |
| `@RegistersBorrower(r,cb,data)`, `@StartsBorrower(r)`, `@CompletesBorrower(r)`, `@EndsBorrower(r)` | a worker `r` keeps `data` for callback `cb` from start until it completes or ends |

## What runs where

Every rule and compiler warning is one entry in a registry (`jaic_syntax::lints`): its name, category, default level, tag, summary and owner. Levels, `jacket.toml` settings, `-A`, `-W`, `-D` and the `// jailint: allow(...)` comments are resolved in one place for `jaic`, `jailint` and the language server, so they agree.

`jaic` owns the rules that only need what the type checker already saw: the nine listed at the top of this page. They are in `jaic::meaning::rules`, and `jailint` runs the same code over its own compile. `jailint` owns the rest.

A file whose first lines say a tool generated it (`Generated by`, `DO NOT EDIT` and the like) is not edited by hand, so the style and pedantic rules of `jailint` skip it. Its other rules run there as anywhere. This follows from a rule's category, so no rule decides it for itself.

Cost follows what is switched on:

- A rule that is allowed does none of its work. `jaic` works out the rules that are on before the compile, from the flags and from the `[lint]` section of the nearest `jacket.toml`, and a compile with every rule allowed keeps nothing for them.
- Name resolution sets a `used` bit on the entity (or on the import) it returns, one store. A rule reads the bits afterwards, and only for the program's own files, never the standard library's. The compile also keeps the parse and tokens of those files, so a rule does not read them again.
- A file is read again only when it can have a finding: it declares a variable no name resolved to, has an import nothing went through, calls a `@UseResult` procedure as a statement, or writes the text a rule looks for.
- `unreachable_declaration` needs the use graph, which only the editor's record holds, so the compile records it only while that rule is on. It is off by default.
- The editor keeps its own used-name record, which is taken back when an edited body is checked again. A bit cannot be taken back, so the editor's lint pass does not read the bits.

The language server publishes the findings of `jaic`'s rules as soon as the compile is in and the rest after the lint pass. A suppression naming a rule that only `jailint` runs is judged by the lint pass: `jaic` alone judges only the names of its own rules.

## Rules

Each rule has a category that sets its default level:

- `correctness` denies.
- `suspicious`, `complexity`, `style` and `perf` warn.
- `pedantic` and `restriction` are off.

A category name works wherever a rule name does (`-W pedantic`, `[lint.rules] pedantic = "warn"`). A rule's own entry beats its category, and later flags beat earlier ones.

[The lint reference](../reference/lint-rules.md) lists every rule with its category, default and summary, followed by its `### <rule>` section from this page. The docs site gives each rule a page. Every finding ends with a link to that page. The language server sends the link as the diagnostic's `codeDescription`, which editors make clickable.

Each rule's section reads on its own, so anchors to other rules keep working and other anchors point back to this page.

### absurd_comparison
An unsigned value is never below zero, so `u >= 0`, `u < 0` and their relatives is always true or always false, and counting down an unsigned `i` with `while i >= 0` never stops. The same goes for the bottom of a signed type (`s8 < -128`). Only the low end is checked.

### almost_swapped
Reports two consecutive statements that look like an attempted swap, `a = b; b = a;`, where both sides have the same type and no side effects. The second statement copies the value the first one has just written, so nothing is swapped.

### approx_constant
Reports a literal that approximates a named constant. It needs at least four significant digits, since `3.14` is a rough value on purpose, and the digits have to match the constant up to where the literal stops, whether it was rounded or cut off.

### assert_constant
Reports `assert(true)`, which can never fail, so it's left over from a placeholder or a replaced condition. Only the literal `true` counts, and `assert(false, "unreachable")`, how a program says a path mustn't be reached, is never reported. The call has to be to a procedure noted `@AssertsArgument`, such as the library's `assert`.

### autocast_in_arg
`xx` in an argument makes the call depend on the parameter's type. Changing `draw` to take a `float` instead of an `s32` changes what `xx` does at every call, and nothing at the call says so.

### autocast_used
`xx` takes its target type from the context, so the line doesn't say what the value becomes, and changing the type on the left silently changes the conversion on the right.

### bad_bit_mask
`x & m` only has bits of `m`, so it can never equal a constant with a bit outside `m`, and `x | m` always has all the bits of `m`, so it can never equal a constant that lacks one.

### banner_comment
Reports a comment, line or block, that is nothing but three or more of `-=*#~_`, such as `// ------`.

### bitwise_precedence
Jai puts all the bitwise and shift operators one level above `*` and groups them left to right, so `1 << n - 1` means `(1 << n) - 1`.

### bool_comparison
Reports a comparison with `true` or `false` when the other side is a `bool` that isn't constant.

### bool_to_int_with_if
Off by default, since many find the `ifx` easier to read than the cast.

### broken_doc_link
Only comments directly above a declaration (or trailing a field or parameter) are read. Links resolve like the language server's. Generated files are skipped, since the comments a bindings generator copies from a C header use brackets for other things.

A name declared only in another target's `#if` branch is in no scope of this compile. A link the compile cannot resolve is therefore also looked up in the module's declarations on every target. Those are read by parsing the files its entry reaches in both branches of each `#if` (`jaic::module_files::declarations`, the same files `jacket doc` reads, including those of the `internal/` modules that a facade module such as `Windows` re-exports):

- `[name]` and `[name.member]` resolve when the documented file's module declares `name` where that file can see it.
- `[Module.name]` resolves when that module exports `name`.
- Members of such a declaration are not checked.

A bare `[name]` is also accepted when a module the documented file imports exports `name` (`module_files::publishing_modules`, as the doc site resolves it).

### cognitive_complexity
Scores how hard a procedure is to follow and reports the ones over `max-complexity`. Off by default.

### constant_condition
Reports the condition behind a branch that never runs, such as `if count < 5` inside `if count > 10`, or an `else` after a test that always holds. It reads the compiler's reachability facts (`jaic::sema::reachability` and `jaic::ide::values`, which also drive the editor's fading). A condition that depends on the target (`OS`, `CPU`, `ARCHITECTURE`, a size or alignment that differs between targets, or a constant built from them) isn't reported, and the code it guards isn't faded, because another target takes the other branch.

### context_spelling
Only reports a `Context` that no declaration provides, so one your program declares or imports is left alone.

### defer_frees_returned
Reports a `defer` that frees a local or parameter which is then returned. The `defer` has to be a single call that frees its first argument. `use_after_free` leaves that value to this rule, unless its own level is higher.

### defer_in_loop
A loop body's scope ends on every iteration, so `defer free(buffer)` inside it frees a buffer declared outside after the first pass.

### detached_doc_comment
Reports a top-level procedure, struct or enum with a blank line between it and a comment above that reads as a sentence, meaning at least three words, starting with a capital or a backtick and ending in `.`, `!` or `?`. Section headings, commented-out code, `jailint:` directives and `TODO` markers aren't sentences, and a comment at the very top of a file is its header. The editor offers to close the gap, while `--fix` leaves it, since the comment may belong to the section below.

### double_free
Reports a value that was freed or closed on every path and is then freed or closed again (`free(p); free(p);`, `close(f); close(f);`), following copies and wrappers. It is one of the [lifetime rules](#lifetime-rules).

### dropped_result
Reports a declaration or assignment from a call that returns more values than you name, where the first one dropped is a `bool`. `value := parse(text);` quietly turns a failed parse into `0`.

### duplicate_condition
Reports an `else if` whose condition repeats an earlier one in the chain. The conditions have to be free of side effects, and a call in between starts the comparison over.

### element_count_as_bytes
Reports `xs.count` passed as the byte count of a `@TakesByteCount` procedure, such as `memcpy`, when the elements are wider than a byte. It only fires when `xs.data` is another argument of the same call, so that the count clearly describes that array.

### enum_member_prefix
Reports an enum with two or more members that all begin with its name, ignoring case and `_` (`Token_Kind` and `TOKEN_KIND_IDENT`), and each have something left after it.

### erasing_op
Reports an integer operation that is zero whatever its other operand holds, such as `x * 0`, `x & 0` or `x % 1`. Inside an index or array literal it is left alone, where a `0 *` lines a row up with its neighbours.

### excessive_bools
Reports a procedure with more `bool` parameters than `max-bools`. A parameter counts when its type is written `bool`, or it has none and defaults to `true` or `false`.

### excessive_nesting
Reports blocks nested deeper than `max-nesting`, where a level is a braced block or a `switch`, and `else if` chains and `#if` add none. Off by default.

### exit_in_module
Reports a call in a module that ends the process. A file belongs to a module when it, or a folder above it, has a `module.jai`, with no `tests` or `test` folder in between, since those hold programs that use the module.

### field_reassign_with_default
Reports a struct declared with no value (`p: Point;`) whose fields are assigned right after. Naming them in the literal sets them where the variable is created, the other fields keeping the declaration's defaults, so a later edit can't separate the two.

### float_equality
Reports `==` or `!=` between two computed floats. Comparisons with a constant (`x == 0`), the NaN test `x != x` and comparisons inside operator procedures aren't reported. Off by default, because exact comparison is often deliberate.

### float_loop_counter
Adding `0.1` ten times doesn't give `1.0`, so whether a loop with a float counter runs ten times or eleven depends on rounding error, which grows with the number of iterations.

### format_push_string
Reports a call of a procedure noted `@AppendsString` (the library's `append` of a string) whose string is itself a call of one noted `@FormatsToString` (`tprint`, `sprint`).

### freestanding
It is for code meant to run with no operating system (`OS == .NONE`), and it reads the code as written, so it works whatever target you lint. Compiling for the target (`jailint -target aarch64-none-elf`) still reports what simply fails to build. Off by default (`restriction`).

```jai
main :: () {
    names: [..] string;
    array_add(*names, "ada");       // the default allocator has no heap here
}
```

It reports:

- **OS-only modules**: an `#import` of a module that asserts its systems and leaves `NONE` out (`Thread`, `Process`, `POSIX`), or that loads or imports one at its top level (`File`, through its unix bindings). The systems are read from the `#assert`, as `jacket doc` shows them, so there's no list to maintain. A top-level `#if` is followed down the branch that holds for `NONE`, an import under `#if` is skipped, and a module that fails for `NONE` without any `#assert` on `OS` isn't found.
- **The default allocator**: `alloc`, `New`, `NewArray`, `array_add` or `tprint` reached from `main`, a `#program_export` procedure or an `@Interrupt` procedure without a `push_allocator` or `push_context` naming a context around the call. Calls into your other files are followed, with the finding at the call that leads there, and calls into the standard library are not.
- **Interrupt handlers that do too much**: in an `@Interrupt` procedure and what it calls, allocation (even with an allocator pushed), `print`, `write_string`, `log`, locks and calls that block (`sleep_milliseconds`, `wait`, `wait_for`).
- **Unbounded stack**: a procedure in a call cycle (once per cycle, at its first member in the file), and one whose locals add up to more than `max-frame-bytes`.
- **Work the CPU can't do**: `float64` arithmetic, or `s64` division in a loop, on a freestanding target whose CPU has no double-precision unit or 64-bit divide. AArch64 has both, so this stays quiet until 32-bit microcontroller CPUs are added.

Turn it on with `-W freestanding` or `[lint.rules] freestanding = "warn"`, and set the frame limit, 1024 bytes by default, in `[lint.freestanding]`:

```toml
[lint.rules]
freestanding = "warn"

[lint.freestanding]
max-frame-bytes = 512
```

### identical_branches
Reports branches that are the same, compared token by token. Empty branches, `#if` and the last link of an `else if` chain are left alone.

### identical_case_bodies
Reports cases with the same body. Off by default, since one case per row is sometimes the clearer table.

### identical_operands
Reports the same expression, with no calls in it, on both sides of a comparison, `-`, `/`, `%`, `&`, `|`, `^`, `&&` or `||`. Float `==`, `!=` and `-` are left alone, being NaN tests, and so are operator procedures.

### identity_op
Reports an operation that changes nothing. Inside a larger expression, `0 + x`, operations in indexes and array literals and shifts by `0` are left alone, since they line up with their neighbours.

A statement that stores the unchanged value back (`x = x + 0;`, `x *= 1;`, `x <<= 0;`, `x &= ~0;`) is reported as a whole, and the fix removes it along with its line. The target has to be free of calls, so `a[next()] += 0;` is left alone. `x = x;` belongs to `self_assignment`, which has no fix.

### if_not_else
Reports a negated condition with an `else`. Off by default, since putting the exceptional or shorter branch first is often right.

### impossible_comparison
Reports comparisons that can't all hold. It only looks at integer expressions compared with integer literals, within one run of `&&` or `||`.

### incomplete_enum_switch
Lists the enum members that no case mentions. Mark the switch `#complete` so that the compiler keeps the list complete, or add `case;` to name the fallback.

### index_only_loop
Reports a loop over `0..xs.count-1` that uses its index to reach the elements of `xs`. It becomes `for xs`, or `for *xs` when elements are written, with other uses of `i` becoming `it_index`. Loops that could change `xs` some other way are left alone: a call that may write memory the loop doesn't own, or a store through a pointer or to a global. `break i` and `continue i` keep `--fix` away.

### infinite_loop
Reports a loop whose condition reads only locals, parameters and literals that the body never changes. Loops whose body has `break`, `return`, `#insert`, `#asm`, `using`, a macro call or a taken address are skipped.

### int_plus_one
Reports `x >= y + 1` and its relatives, for integers and only the literal `1`. The editor offers the strict comparison, but `--fix` leaves it, because where `y + 1` wraps at the top of the type the two forms differ.

### integer_division_in_float
The operands of a division are typed before the result is cast, so two integers divide as integers first and the fraction is already gone.

### jaic_numeric_type
`s128`, `u128`, `float16` and `float128` are jaic extension types, and this flags them in code that wants to avoid extensions. Off by default (`restriction`).

### large_stack_array
Locals live on the stack, which is small (a thread's is often 1 MiB or less) and shared with deep recursion, so a local of a megabyte can overflow it, with nothing but a crash to show for it.

### leaked_allocation
Reports a local holding newly allocated memory that the procedure never frees, returns or passes on, and a `return`, `break` or `continue` that leaves before it did. An exit is quiet where the local may hold nothing: under a condition that mentions it (`if !x return;`), after `if x { .. }` that always leaves, and, right after `x := read(*r);`, under a member of `r` (`if r.bad return;`). Off by default, since ownership conventions differ and a program that allocates once for its whole run may leak on purpose.

### leaked_temporary
Reports a call of a procedure that allocates its result (`sprint`, `join`, `copy_string`, ...) where the result is read on the spot and dropped: an operand of a comparison, the receiver of `.count` or of an index, or a value argument of a `@PrintLike` call.

### loop_with_break_condition
Reports a `while true` (not one in a macro) whose body starts with an `if`, without an `else`, that only does an unlabelled `break`, with or without braces. The condition belongs on the `while`.

### lossy_xx
Reports `xx` converting a number to a type that can't hold every value of it. Constants, `xx` with a modifier and values masked or shifted to fit aren't reported. Off by default, since narrowing with `xx` is ordinary Jai style.

### magic_number
Reports a decimal literal written directly as an operand of `+ - * / %` or a comparison, or as the value of an assignment (`x = 37;`, `x += 37;`). Off by default.

### manual_array_find
Reports a `for` over an array whose body is a single `if` without an `else`, comparing the loop's value (`it` or its name) with another expression of the same type that doesn't mention the loop's names, and assigning `true`, `false`, the value or the index to variables outside the loop before a `break`. Loops over pointers, in reverse or with a custom iterator are left alone, as are searches that compare a member (`it.id == key`), which need a comparison procedure. There is no fix.

### manual_assign_op
Reports `x = x + y` where `x += y` says the same. The target has to be free of side effects and the operation has to keep its type.

### manual_clamp
Reports a clamp written out by hand, for numbers with constant bounds where the lower isn't above the upper (a swapped pair is for `min_max`).

### manual_index_counter
Reports `n := 0` right before a forward `for` (in a block, a `case` body or an `#if` branch) with `n += 1` at the end of the body (or `defer n += 1`), where `n` isn't used after the loop, since `it_index` already counts. Loops that use the counter in a `defer` or where the index's name means something else, and loops with an `#insert`, aren't reported.

### manual_memcpy
Reports a `for` over a range from `0` whose only statement is `dst[i] = src[i];`, where `dst` and `src` are different names or member paths, both arrays or pointers, with the same element type.

### min_max
Reports a minimum and maximum that contradict each other, so the result is constant. It needs literal bounds and procedures that pick the smaller or larger argument, such as the library's `min` and `max`.

### misrefactored_assign_op
Reports `a op= a op b`, with the same operator on both sides and a side-effect-free target of a number type spelled the same in both places, which applies `a` twice. For `+ * & | ^` on integers it also covers `a op= b op a`.

### missing_doc
Reports an exported top-level procedure, struct, enum or union (everything before `#scope_file` or `#scope_module`) with no comment directly above it.

### mixed_case_hex_literals
Reports a hexadecimal literal that mixes upper and lower case. It reads tokens, so it needs no types, and literals in macros and generated files are skipped.

### modified_range_bound
Reports a loop that changes the local named as the end of its own range, such as `n` in `0..n-1`, which was read once before the loop began. Bounds like `xs.count` are left alone.

### narrow_pointers
Off by default. Turn it on for a project that builds for a 32-bit or 16-bit CPU (`[lint.rules] narrow_pointers = "warn"`). It flags:

- a bit operation that reaches bit 32 or above of a value made from a pointer;
- `cast(*u64)` or `cast(*s64)` of a `**T`;
- an integer constant of 2³² or more cast to a pointer.

It reads types only, so it does not depend on `--target`. It does not yet re-evaluate `size_of` constants under a 4-byte pointer, or compare `#foreign` integer widths with the C aliases.

### needless_bool
Reports `ifx c then true else false` and `if` statements that only return or assign `true` and `false`, such as `if c return true; return false;`, where the condition itself will do. The trailing form is left alone when an earlier guard in the block also returns a literal.

### needless_continue
Reports an unlabelled `continue` at the end of a `for` or `while` body, or at the end of a branch of an `if` that is the body's last statement.

### neg_cmp_float
Every comparison with a NaN is false, so `!(a < b)` is true for a NaN where `a >= b` is false.

### neg_multiply
Reports multiplying by `-1` to negate, for signed integers and floats and only the literals `-1` and `-1.0`.

### no_effect
Reports an expression statement with no call in it. The editor offers what you probably meant: `==` becomes `=`, `x + 1;` becomes `x += 1;`, a procedure name gets `()`, and anything else is removed.

### note_ends_with_separator
Reports a plain note (not `@"..."`) whose text ends with `,` or `;`. The punctuation is part of the note, so it no longer ends the parameter list or statement, and the editor offers to put a space before it.

### platform_leak
Reports code meant to build everywhere that imports a module asserting an operating system it won't be built for, such as `#assert OS == .LINUX || OS == .MACOS` in `POSIX`. Otherwise you find out only when someone builds for that system. [Portability settings](#portability-settings) say which code this covers.

### pointer_into_resizable
A resizable array that outgrows its storage gets a new block and frees the old one, so a pointer taken into the old one dangles. This rule uses the [lifetime engine](#lifetime-rules), and `pointer_lifetime` also covers removals and moves.

By default it reports growth that happens on every path, and strict mode also reports growth on one branch:

```jai
first := *names[0];
if verbose  array_add(*names, "grace");
print("%\n", first.*);   // strict: `first` may outlive the storage it refers to
```

See [Must and strict](../book/memory-safety.md#must-and-strict) for the full example and output.

### pointer_lifetime
@experimental. The successor to `pointer_into_resizable`, off by default (`-W pointer_lifetime`). It follows the checked control flow, so it sees every branch, loop, `defer`, labelled jump, `#if` choice and macro expansion the compiler took, for each polymorphic instance.

It fires only when every path from `p := *xs[i]` to a use of `p` passes a call that grows `xs`. What a procedure does to its arguments is inferred from its body and those it calls, through allocators, wrappers and recursion, so `push :: (s: *Stack, v: int) { array_add(*s.items, v); }` grows `s.items` without a note. A call grows only if it does so on every path that returns, one that grows only when out of capacity being a "may" that strict mode reports, and `@GrowsArray` still works as a stated contract.

When the growth is several calls deep, the finding lists the chain (up to seven calls, eliding the middle). A path that takes the pointer again, replaces `xs` or runs inline assembly makes the use unknown, and unknown is quiet. The finding points at the use, with labels where the pointer was derived and at the last invalidating call on each path:

```
12 |     p := *xs[0];
   |          ------ pointer derived here
14 |     grow(*xs);
   |     --------- `xs` storage invalidated here
15 |     sink(p);
   |          ^ pointer used here after its storage was invalidated
```

The pointer is followed through copies in other locals and struct fields, pointer arithmetic, casts and views or strings made from the array (`v: []int = xs;` then `v.data`).

- `*outer[0].inner[0]` points into the inner array, so growing `outer` leaves it alone.
- `*outer[0].inner` points into `outer` and is invalidated.
- A `@GrowsArray` call that returns a pointer into its argument (`p := array_add(*xs);`) counts as a fresh derivation.
- Reading `v.count` or replacing `v.data` after growth is not a use.

Anything reached through a pointer the rule can't resolve is unknown and stays quiet, such as a heap field a callee could rebind, an overlapping union field, or a struct passed as another struct type with `cast(*B) *a` whose member has no twin of the same type at the same offset. A callee that keeps or writes through a pointer argument in a way that can't be followed makes only that argument unknown. `JAILINT_LIFETIME_STATS=1` prints for each file how many bodies were analysed and why others were skipped.

### Lifetime rules

`use_after_free`, `double_free`, `returned_local_address`, `temp_storage_escape`, `pointer_into_resizable`, `remove_in_for` and `pointer_lifetime` share one engine over the checked control flow. They differ only in which storage they watch: heap blocks, stack frames, temporary storage, array buffers, element slots, workers. Each finding labels where the pointer came from and what invalidated it.

**Must and strict.** By default (`must`) a rule fires only when every path invalidates. `strict` also reports "may" effects (growth only when full, conditional frees, sorts) and anything a foreign or unknown procedure could do to an argument it was given:

```toml
[lint.lifetimes]
mode = "strict"     # default "must"
```

`--lifetime-mode strict` overrides the file. Strict findings show one shortest path with its branch choices and how many other paths lead there ("infinitely many" around a loop).

**Replaced fields.** What a body frees through a parameter's field depends on where it frees.

- `h.p = q; free(h.p);` frees `q`, the second argument, so a caller that still uses `q` is reported.
- `free(h.p); h.p = q;` frees what `h.p` held on entry. A caller does not yet report a use of that old pointer when the call also replaces the field.

A store is followed to a later free in the same body when every path between them is free of calls and other writes to memory the body does not own. Branches and loops over locals are fine. A free that a store reaches on only some paths still reads as the field's old value.

**Retained parameters.** A body that stores one pointer, string or slice parameter into a field of another on every return leaves that field holding it for its callers. Examples are `r.item = n;` and `r.label = text;`, directly or through a wrapper.

- Freeing `n` afterwards leaves `r.item` dangling.
- Handing the body the address of a local while `r` outlives the frame reports `returned_local_address`.
- A store on some paths only, a second write to the field, a stored local or a struct holding pointers claims nothing.

No `@RegistersBorrower` note is needed for this. The note still names the worker protocol (start, completion) that a body can't show.

**Indirect calls.** A procedure value with a known set of targets (a local, a constant, a factory's result) counts as calling all of them. An effect is certain only if every target has it. A parameter or a mutable global could be anything, so in must mode it proves nothing.

**Threads.** A worker given data with `thread_init`-style calls keeps it until it completes or is deinitialized. Freeing that data first, or letting it go out of scope, is a finding. Races are out of scope.

### print_in_module
Reports a module that writes to standard output or error. A file belongs to a module when it, or a folder above it, has a `module.jai`, with no `tests` or `test` folder in between, since those hold programs that use the module.

### push_in_static_if
`#if` adds no scope, so a `push_allocator(a);` directly in an `#if` or `#else` arm lasts to the end of the enclosing block or procedure rather than of the arm.

### range_past_count
Ranges include their end, so `0..xs.count` reads one past the last element. It stays quiet when the body mentions `xs.count`, which may be guarding the index.

### redundant_alias
A narrow style rule, so the fix never changes behaviour. All of these must hold:

- The two statements are adjacent with nothing (not even a comment) between them.
- The first name appears exactly twice in the body.
- The types are identical.
- No `#insert`, `using`, notes or flags are involved.

### redundant_cast
Reports a cast to the type the value already has. Aliases such as `c_long` differ between platforms, so the value has to be declared with the same spelling of the type.

### redundant_deref
Reports `p.*.member` where `p` points to a struct or union, since `p.member` does the same.

### remove_in_for
Removing the current element moves another into its slot, which the loop then steps past. It fires when a removal at the cursor reaches the loop's step on every path, a removal inferred through a wrapper included, and a `break`, a `return` or writing the index yourself stops it.

### returned_local_address
Reports returning a pointer to a local, a parameter the procedure has its own copy of (a number, or a struct or array whose own address it takes), a `for` variable or a view of a local fixed array, following copies, fields and `Any`. Literals that the compiler keeps alive are fine.

### reversed_range
Reports a forward range that runs backwards: integer literals with the start greater, or `xs.count-1..0`. Counting down is written `for < i: 0..10`. The fix changes behaviour, so only the editor offers it.

### self_assignment
Reports `x = x;`. It isn't fixed automatically, because the mistake may be in the other side.

### shadowed_it
Reports an unnamed `for` inside another where the inner loop uses its own `it` and the outer one reads its `it` again afterwards. Saving it with `row := it;` before the inner loop is the usual idiom and isn't reported. It also reports a range loop inside another loop that counts up from 0 in a named counter and reads `it_index`, which only repeats that counter.

### shadowed_local
Reports a declaration (`name := ...` or `name: T`) in a nested block, loop body or `case` whose name is a parameter or a variable declared earlier in an enclosing block of the same procedure.

### shift_overflow
Reports a shift by at least the width of the type. The result is `0` (`-1` for `>>` on a negative signed value) whatever the operand holds, and the compiler accepts it.

### single_case_switch
Reports a switch with one case of one value and at most a default, which reads better as an `if`.

### string_literal_write
String literals are read-only and equal literals share storage, so writing into one is a runtime error in the interpreter and a crash in a native build.

### temp_storage_escape
Reports temporary memory kept past the reset or restored mark (`auto_release_temp`) that frees it. Off by default, since returning a temporary string from a helper is a common and documented convention. Values baked at compile time are copied out, so a `tprint` in a constant is fine.

### todo_marker
Reports `TODO`, `FIXME`, `XXX` and `HACK` in capitals standing alone, so `TODO:` and `(FIXME)` count while `todo`, `TODOS` and `AUTODOC` don't.

### too_many_arguments
Reports a procedure with more parameters than `max-arguments`, counting defaulted, baked (`$T`) and variadic ones.

### unchecked_directive
Each `#no_abc`, `#no_aoc` and `#asm` needs a comment on its own line or the line above, saying what makes it safe.

### unclosed_resource
Reports a local that received something from an `@Opens` call and that nothing closes.

### unconditional_recursion
Reports a named procedure that calls itself on every path and so never returns. The usual cause is a rename: `free :: (pool: *Pool)` ending in `free(pool)` calls itself, where `free(cast(*void) pool)` would call the library's `free`. Overload resolution decides which procedure a call reaches, so a call that picks another overload isn't recursion.

It is reported when the first statement that can matter calls the procedure somewhere that always runs, with nothing returning before it and, for an `if`, both branches doing so. A call under `&&`, `||`, an `ifx` branch, a loop body or a `switch` case doesn't count, and polymorphic procedures and macros aren't checked.

### uninit_read
Reports a read of a variable declared `= ---` before anything is written to it (`x: int;` is zero and isn't reported). The first mention after the declaration in the same block decides, and a write anywhere, even inside an `if`, ends the check, so only straight-line reads are reported.

### union_read
A union records nothing about which member was written last, so reading one is only as safe as the code around it. Off by default, and turned on in this repository for `stdlib/**` outside tests. A read of `v.m` counts as checked when it is:

- inside an `if`, `while`, `ifx` or `switch` whose condition reads another member of `v` (the tag) or passes `v` to a call (`if is_table(v)`), or after an `&&` or `||` whose left side does;
- after an earlier `if` or `assert(...)` on the tag in an enclosing block (`if v.kind != .TEXT return "";`);
- after the procedure assigns `v` or a place inside one of its union members, declares `v` with a value, or takes `*v` (`XNextEvent(display, *event)` fills it), so a deliberate pun such as `b.f = x; return b.u;` passes;
- in memory reached through a pointer parameter of a `#c_call` or foreign procedure (`info._sifields._sigfault` in a signal handler), which the caller filled;
- part of the union's common initial sequence, the fields every struct member begins with, as in C event unions (`event.type`, `event.xany.window`), which also serve as the tag. Fixed arrays used as padding aren't compared, and two plain members of one type share nothing.

The help names the likely tag: the field all the members begin with if there is one (`e.type`, or `p.pong.id` when only struct members share it), else the holder's first enum or integer field outside the union. Tagged unions aren't reported. The check goes by shape, so testing the wrong tag value still counts. A helper whose caller checks the tag says so with an `assert` on its first line, and a view of a binary format that is deliberately read as several members takes an `allow` with the reason.

### unknown_allow
Reports a name in a comment's `allow(...)` or `allow-file(...)` that isn't a rule, a category or `all`, and a block comment holding a `jailint:` marker, which is not read.

### unnecessary_force_cast
`,force` reinterprets the bits of a number as a float (or back), or of one aggregate as another of the same size, and skips the range check of a narrowing integer cast. This reports it where a plain cast would do.

### unnecessary_semicolon
Reports an empty statement in a block, a `case`, a procedure body or at the top level of a file.

### unpaired_lock
Reports a `@Locks` call made as a statement with an argument (`lock(*state.mutex);`) at the top level of a procedure body, when some path reaches a `return` or the end of the body without an `@Unlocks` call on the same argument or a `defer` of one.

### unportable_asm
Reports an `#asm` block in code built for a CPU that can't hold it: x86-64 blocks go under `#if CPU == .X64`, `#asm ARM64` blocks under `#if CPU == .ARM64`, each with a plain path in the `else`. Every file is compiled for each CPU of `[lint.portability] cpus`, so the findings are the same on every machine. A block that only compile time runs isn't reported. A procedure nothing calls is checked; a polymorph or `#expand` that is never used isn't.

### unportable_run
Reports a plain `#run` that makes a call which some machine building the program can't make, such as starting a process: in a cross build it describes the target, and the compiler answers only some of the target's calls on another system. The finding names the call and the machines, with a note for each call on the way there. Calls under an `#if` or branch that the target doesn't take aren't reported, and neither is `#run,host`. Where `#run,host` would change the result (the code reads `OS`, `CPU` and the like), the finding says so. A `#run` that fails doesn't hide the ones after it, and the workspaces a failed build made are checked too. It can't see past a failed `#run` that gives a constant (`X :: #run f();`): that ends the compile, so later constants aren't checked until it's fixed.

With the rule on, every file is compiled for each system of `[lint.portability]` `targets`, and the editor marks the calls on the way in your project's files. Off by default:

```toml
[lint.rules]
unportable_run = "warn"
```

### unreachable_declaration
Follows uses from a program's roots, the entries, tests, benches, build files and examples that `jailint` compiles, and reports top-level declarations nothing reaches. `#run`, `#if`, notes, `#program_export` and the entry point are roots too. A file several programs share is reported only if none of them uses the name, a module's exported names are never reported, and it stays quiet if the program didn't compile cleanly. Off by default.

The editor offers to delete the declaration with the comments directly above it, which `--fix` leaves alone, since what is reachable depends on the roots `jailint` was given.

### unreadable_literal
Reports a number with no `_` that has six or more decimal digits, eight or more hex digits or nine or more binary ones. Off by default, as the standard library alone has thousands of such constants.

### unsigned_range_end_minus_one
Ranges include their end, so `0..n-1` visits the `n` indices below `n`, but with an unsigned `n` of `0` the end wraps around (or stops the program, with overflow checks on) instead of giving an empty loop.

### unused_import
Reports an import nothing went through. An unnamed one counts as used if any lookup went through it, or, to be safe with unchecked code, if your files mention a name it exports. An unnamed import of a module with `#add_context` or a top-level `#run` is never reported: importing it has an effect.

### unused_note
Off by default. A note counts as read when compile-time code of the check loaded, copied or compared equal its text (note readers). These notes are not reported:

- notes the compiler reads;
- the [declaration notes](#declaration-notes);
- the notes `jacket test` and the native library build read (`@test`, `@native`);
- `@jailint_allow`;
- notes in a check that did not finish or ran no compile-time code (untrusted).

A note in a file several programs load counts as read when any of them read it.

The editor offers to remove the note. `--fix` leaves it, since whether the note or the metaprogram is wrong is the author's call.

### unused_parameter
`jaic` reports this too, from what its own compile recorded, and `jailint` runs the same check. It only looks at procedures whose every caller is in view: named, only ever called (never taken as a value), called at least once, not overloaded or exported, and without `#c_call`, `#foreign`, `#expand` or notes.

### unused_private_declaration
Reports a procedure, struct, enum, constant or variable declared after `#scope_file` whose name appears nowhere else in the file. A mention in its own declaration doesn't count, so a procedure that only calls itself is unused, while mentions in code an `#if` left out do.

`--fix` deletes the declaration with the comments directly above it and one blank line, except one that runs code at compile time (`#run`, or a call in its value) or a variable whose initializer may have effects. The editor also offers to export it, putting `#scope_export` before it (in place of a `#scope_file` right above) and `#scope_file` after it, so that no other declaration changes scope, the latter omitted when the file ends there or another scope directive follows.

### unused_result
Reports a discarded result of a procedure declared `@UseResult`, as many in `Basic`, `String` and `Math` are. Your own `trim` is left alone unless it carries the note. A call that passes a pointer may change what it points to, so it is left alone, unless the procedure is also noted `@Locks`, as `Io.lock` is.

### unused_suppression
Reports a name in a `// jailint: allow(...)`, `allow-file(...)` or `@jailint_allow(...)` that silenced nothing, on the name or on the whole note.

`--fix` takes the name out of a comment's list, or removes the whole comment when no other name or trailing words are left. It leaves `@jailint_allow` notes alone.

### unused_variable
`jaic` reports this too, from what its own compile recorded, and `jailint` runs the same check. A name that appears anywhere else in its block is never reported, which covers code excluded by `#if` and `#asm`.

### use_after_free
Reports a pointer read after every path to the read freed its storage, whether by `free(p)`, `array_reset(*xs)` with a pointer into `xs` still held, a wrapper that frees or a `defer` that has already run. Reading `xs.data` again after `array_free(xs)` or `free(xs.data)` counts too. It is one of the [lifetime rules](#lifetime-rules).

### useless_format
Reports a call of a procedure noted `@FormatsToString` (the library's `tprint` and `sprint`) whose format is exactly `"%"` and whose only value is already a `string`.

### useless_resizable
A resizable array allocates and has to be freed, while a handful of elements known up front fit in a fixed array on the stack (`parts: [2] string`).

### using_pollution
Reports a `using x;` statement, a `using x: T;` declaration or a `using` parameter whose struct has a member with the name of something already in scope: a parameter, a visible variable, a top-level declaration of the file that isn't a procedure or type, or a member from an earlier `using` in the procedure. The members are the struct's own and those of the structs it `using`s, through pointers too, narrowed by `using,only(...)` and `using,except(...)` (other filters are skipped). Members named `_` or unnamed are ignored, as are macros. Off by default, since structs often share names like `x` or `name` with the variables around them without harm, and there is no fix.

### wrapping_constant
A constant takes the type of the other operand, even when its value is outside that type's range but fits its bits, so with `h: s32` the division `(0xffff_ffff - 40) / h` divides `-41` by `h`. It's reported for `/`, `%`, `/=`, `%=` and ordering comparisons, where the wrapped value changes the answer.

### zero_ptr
Reports `cast(*T) 0` (or `0x0`) without cast modifiers, where `null` says it.

### Left out on purpose

- `never_loop`, `collapsible_if`, `needless_return`, `redundant_else`, `manual_swap`, `len_zero`, `cmp_null` and `nonminimal_bool` flag code that is idiomatic in Jai, or suggest nothing better.
- `cast_possible_truncation` and `cast_sign_loss` are covered by `lossy_xx`.
- `out_of_bounds_indexing` isn't needed, since the compiler checks constant indices.
- `suspicious_assignment_formatting` isn't either, since `jaifmt` normalizes it.

## In editors

Diagnostics carry the rule's name as `code` and link to its section above. A finding with a fix gets a quick fix under its title, one `--fix` wouldn't apply being offered without being preferred, and some have a second (`unused_private_declaration` offers to delete the declaration or export it). `deny` rules show as errors, and settings come from the `[lint]` table of the nearest `jacket.toml`.
