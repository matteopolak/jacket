# jailint (Jai linter)

`jailint` reports mistakes and unidiomatic code in Jai programs and fixes the ones it safely can. It runs its rules on the program after `jaic` has type-checked it, so each rule knows every expression's type and what every name refers to. `jailsp` shows the same findings in editors, with quick fixes.

The rules about unused and unreachable code (`unused_variable`, `unused_parameter`, `unused_import`, `unused_private_declaration`, `unused_note`, `unused_result`, `unreachable_declaration`, `unknown_allow`, `unused_suppression`) belong to `jaic`: `jaic -check` reports them too, with the same levels, flags and comments. `jailsp` shows them as soon as the compile is in, before the rest of the lints.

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

Settings live in the `[lint]` table of `jacket.toml`. `jailint` finds the file by walking up from the first path, or you pass `--config`. Files from other listed roots use their own nearest `jacket.toml`. `-A`, `-W` and `-D` override the file.

Unknown settings warn. Unknown rules or levels are errors, so a typo cannot leave a rule on.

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
magic-number-in-tests = false                            # also check `tests`/`test` folders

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

The last override that names the rule (or its category) beats `[lint.rules]`. Command-line flags beat both. Other settings are not per path.

### Portability settings

`[lint.portability]` tells `platform_leak` which code must build everywhere. A file is checked for a system unless one of these leaves the system out:

- the most specific `platforms` glob that matches the file;
- a `// jailint: platforms(linux, macos)` comment before the file's first line of code.

```toml
[lint.portability]
targets = ["linux", "macos", "windows"]                  # the default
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

`exclude` applies to the files found by walking a folder. A file named on the command line is always checked. Walking a folder also skips what git ignores (`.gitignore`, `.git/info/exclude`, your global ignore file), such as build output and downloaded sources, and reads only tracked files and untracked files that are not ignored. Outside a git work tree it walks every folder that is not hidden. Inside one it needs `git`: without it the walk stops with an error, and naming the files avoids it.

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

Rules are comma-separated. `all` means every rule. A `_` prefix marks an unused variable or parameter as intentional.

`unknown_allow` reports an unknown name. `unused_suppression` reports a suppression that silences nothing.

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

The linter infers most lifetime effects from procedure bodies. Write these notes only where a body can't say it: foreign procedures, sorts and other "may" effects, and logical meaning a body hides. The [lifetime rules](#lifetime-rules) read them.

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
An unsigned value is never below zero, so counting down an unsigned `i` with `while i >= 0` never stops.

### almost_swapped
Two consecutive statements with side-effect-free sides of the same type.

### approx_constant
Needs at least four significant digits (`3.14` is a rough value on purpose) and a match where the literal stops, rounded or cut off.

### assert_constant
The call must be to a procedure with the `@AssertsArgument` note (the library's `assert`).

### autocast_in_arg
The call site then depends on the parameter types. Changing `draw` to take a `float` instead of an `s32` changes what `xx` does at every call, and nothing there says so.

### autocast_used
`xx` takes its target type from the context, so the line does not say what the value becomes. Changing the type on the left silently changes the conversion on the right.

### bad_bit_mask
`x & m` has only bits of `m`, so a constant with a bit outside `m` is never equal to it. `x | m` always has the bits of `m`, so a constant missing one never equals it.

### banner_comment
A comment of three or more of `-=*#~_` and nothing else, line or block (`// ------`).

### bitwise_precedence
Jai gives all bitwise and shift operators one level above `*`, grouped left to right, so `1 << n - 1` is `(1 << n) - 1`.

### bool_comparison
Only when the other side is a non-constant `bool`.

### bool_to_int_with_if
Off by default, since many read the `ifx` more easily than the cast.

### broken_doc_link
Only comments directly above a declaration (or trailing a field or parameter) are read. Links resolve like the language server's.

A name declared only in another target's `#if` branch is in no scope of this compile. A link the compile cannot resolve is therefore also looked up in the module's declarations on every target. Those are read by parsing the files its entry reaches in both branches of each `#if` (`jaic::module_files::declarations`, the same files `jacket doc` reads, including those of the `internal/` modules that a facade module such as `Windows` re-exports):

- `[name]` and `[name.member]` resolve when the documented file's module declares `name` where that file can see it.
- `[Module.name]` resolves when that module exports `name`.
- Members of such a declaration are not checked.

A bare `[name]` is also accepted when a module the documented file imports exports `name` (`module_files::publishing_modules`, as the doc site resolves it).

### cognitive_complexity
Off by default. Scores how hard a procedure is to follow.

### constant_condition
Reports the condition behind a branch that never runs, such as `if count < 5` inside `if count > 10`, or an `else` after a test that always holds. It reads the compiler's reachability facts (`jaic::sema::reachability` and `jaic::ide::values`, the code the editor fades).

### context_spelling
Only a `Context` that no declaration provides. A `Context` the program declares or imports is left alone.

### defer_frees_returned
The `defer` must be a single call that frees its first argument, a local.

### defer_in_loop
The loop body's scope ends every iteration, so `defer free(buffer)` frees an outer buffer after the first pass.

### detached_doc_comment
A top-level procedure, struct or enum with a blank line between its declaration and a comment above that reads as a sentence: at least three words, starting with a capital letter or a backtick and ending in `.`, `!` or `?`. Section headings, commented-out code, `jailint:` directives and `TODO`-style markers are not sentences. A comment at the very top of the file, before any code, is a file header and is left alone. The editor offers to close the gap. `--fix` does not, since a comment above a gap may be meant for the section below it.

### double_free
A value freed or closed on every path, then freed or closed again (`free(p); free(p);`, `close(f); close(f);`), through copies and wrappers. See [lifetime rules](#lifetime-rules).

### dropped_result
A declaration or assignment whose right side is one call that returns more values than the left side names, where the first dropped value (the one right after the last kept) is a `bool`. `value := parse(text);` quietly turns a failed parse into `0`.

### duplicate_condition
Conditions must be side-effect-free. A call in between restarts the comparison.

### element_count_as_bytes
Only when `xs.data` is another argument of the same call, so the count clearly describes that array.

### enum_member_prefix
Two or more members, all beginning with the enum's name once case and `_` are ignored (`Token_Kind` and `TOKEN_KIND_IDENT`), and each with something left after it.

### erasing_op
Left alone inside an index or array literal, where a `0 *` lines up with other rows.

### excessive_bools
A parameter counts when its type is written `bool`, or it has no type and defaults to `true` or `false`.

### excessive_nesting
Off by default. A level is a braced block or a `switch`. `else if` chains and `#if` add none.

### exit_in_module
A file belongs to a module when it or a directory above it holds a `module.jai`, with no `tests` or `test` folder in between (those hold programs that use the module).

### field_reassign_with_default
The fields not named in the literal keep their defaults, as in the declaration. The values are set where the variable is made, instead of in statements that a later edit can separate from it.

### float_equality
Off by default: exact comparison is often deliberate.

### float_loop_counter
Adding `0.1` ten times does not give `1.0`. Whether the loop runs ten or eleven times depends on rounding error, which grows with the iteration count.

### format_push_string
Fires on a call of a procedure noted `@AppendsString` (the library's `append` of a string) whose string is a call of one noted `@FormatsToString` (`tprint`, `sprint`).

### freestanding
Off by default (`restriction`). It is for code that is meant to run with no operating system, on `OS == .NONE`. It reads the code the way it is written, so it works for any linted target. It does not replace compiling for the target (`jailint -target aarch64-none-elf`), which reports what simply fails to build.

```jai
main :: () {
    names: [..] string;
    array_add(*names, "ada");       // the default allocator has no heap here
}
```

It reports:

- **OS-only modules.** An `#import` of a module that asserts its systems and leaves out `NONE` (`Thread`, `Process`, `POSIX`), or that loads or imports one at its top level (`File`, through its unix bindings). The systems are the ones `jacket doc` shows, read from the `#assert`, so there is no list to maintain. A top-level `#if` is followed on the branch that holds for `NONE`. An import under `#if` is skipped. A module that fails for `NONE` without any `#assert` on `OS` in what it pulls in is not found.
- **Allocation through the default allocator.** `alloc`, `New`, `NewArray`, `array_add` and `tprint` reached from `main`, a `#program_export` procedure or an `@Interrupt` procedure with no `push_allocator` or `push_context` (naming a context) around the call. Calls into other files are followed, and the finding is at the call in the linted file that leads there. Calls into the standard library are not followed.
- **Interrupt handlers that do too much.** In an `@Interrupt` procedure and what it calls: allocation (even with an allocator pushed), `print`, `write_string`, `log`, locks, and calls that block (`sleep_milliseconds`, `wait`, `wait_for`).
- **Unbounded stack.** A procedure in a call cycle (once per cycle, at the first member in the file), and a procedure whose locals add up to more than `max-frame-bytes`.
- **Work the CPU cannot do.** `float64` arithmetic, or `s64` division in a loop, when the target is freestanding and its CPU has no double-precision float unit or 64-bit divide. AArch64 has both, so this is quiet until the 32-bit microcontroller CPUs are added.

Turn it on with `-W freestanding` or `[lint.rules] freestanding = "warn"`. The frame limit is `[lint.freestanding] max_frame_bytes`, 1024 by default:

```toml
[lint.rules]
freestanding = "warn"

[lint.freestanding]
max-frame-bytes = 512
```

### identical_branches
Compared by tokens. Empty branches, `#if`, and the last link of an `else if` chain are left alone.

### identical_case_bodies
Off by default, since one case per row is sometimes the clearer table.

### identical_operands
Float `==`, `!=` and `-` are left alone (NaN tests), as are operator procedures.

### identity_op
`0 + x`, operations inside indexes and array literals, and shifts by `0` are left alone inside larger expressions (they line up with neighbours).

A statement that stores the unchanged value back (`x = x + 0;`, `x *= 1;`, `x <<= 0;`, `x &= ~0;`) is reported whole, and the fix removes it with its line. The target must be free of calls, so `a[next()] += 0;` is left alone. `x = x;` is reported by `self_assignment`, which removes the statement the same way.

### if_not_else
Off by default, since putting the exceptional or shorter branch first is often right.

### impossible_comparison
Only integer expressions compared with integer literals, within one run of `&&` or `||`.

### incomplete_enum_switch
Lists the members no case mentions. Mark the switch `#complete` so the compiler keeps the list current, or add `case;` to name the fallback.

### index_only_loop
Becomes `for xs` (or `for *xs` when elements are written). Other uses of `i` become `it_index`.

### infinite_loop
The condition reads only locals, parameters and literals. Bodies with `break`, `return`, `#insert`, `#asm`, `using`, macro calls or taken addresses are skipped.

### int_plus_one
Integers only, and only the literal `1`. The editor offers the strict comparison. `--fix` leaves it, since where `y + 1` wraps (the top of the type) the two forms differ.

### integer_division_in_float
Operands are typed before the cast, so the integers divide first.

### jaic_numeric_type
`s128`, `u128`, `float16` and `float128` are jaic extension types. Flag them in code that wants to avoid extensions. Off by default (`restriction`).

### large_stack_array
Locals live on the stack. It is small (a thread's is often 1 MiB or less) and shared with deep recursion, so a local of a megabyte can overflow it with no message beyond a crash.

### leaked_allocation
Off by default: ownership conventions differ, and a program that allocates once for its whole run may leak on purpose.

### leaked_temporary
A call of a procedure that allocates its result (`sprint`, `join`, `copy_string`, ...) whose result is used where it is read and dropped at once: an operand of a comparison, the receiver of `.count` or of an index, or a value argument of a `@PrintLike` call.

### loop_with_break_condition
A `while true` (macros aside) whose body starts with an `if` without an `else` that only does an unlabelled `break`, with or without braces.

### lossy_xx
Off by default: narrowing with `xx` is common Jai style.

### magic_number
Off by default. Reports a decimal literal written directly as an operand of `+ - * / %` or a comparison, or as the value of an assignment (`x = 37;`, `x += 37;`).

### manual_array_find
Fires on a `for` over an array whose body is one `if` without an `else`. The `if` compares the loop's value (`it`, or the name given to it) with another expression of the same type that does not mention the loop's names. Its body is assignments of `true`, `false`, the value or the index to variables outside the loop, followed by `break`. Loops over a pointer, in reverse, or with a custom iterator are left alone. So are searches that compare a member (`it.id == key`), which need a comparison function. No fix.

### manual_assign_op
The target must be side-effect-free and the operation must keep its type.

### manual_clamp
Numbers with constant bounds, the lower not above the upper (a swapped pair is `min_max`'s).

### manual_index_counter
`n := 0` right before a forward `for` (in a block, a `case` body or a `#if` branch), `n += 1` at the end of the body (or `defer n += 1`), and `n` unused after the loop.

### manual_memcpy
Fires on a `for` over a range starting at `0` whose only statement is `dst[i] = src[i];` with `i` the loop's variable. `dst` and `src` must be different names or member paths, both arrays or pointers, with the same element type on both sides.

### min_max
Literal bounds only, with procedures that select the smaller or larger argument (the library's `min`/`max`).

### misrefactored_assign_op
The same operator on both sides, and a side-effect-free target of a number type spelled the same in both places (`a op= a op b`). For `+ * & | ^` on integers it also covers `a op= b op a`.

### missing_doc
A procedure, struct, enum or union declared at the top level of a file while the scope is exported (the default, until a `#scope_file` or `#scope_module`) needs a doc: the comment directly above it.

### mixed_case_hex_literals
Read from the tokens, so it needs no types. Literals in macros and generated files are skipped.

### modified_range_bound
Only locals named directly in a range end (`n` in `0..n-1`). `xs.count` bounds are left alone.

### narrow_pointers
Off by default. Turn it on for a project that builds for a 32-bit or 16-bit CPU (`[lint.rules] narrow_pointers = "warn"`). It flags:

- a bit operation that reaches bit 32 or above of a value made from a pointer;
- `cast(*u64)` or `cast(*s64)` of a `**T`;
- an integer constant of 2³² or more cast to a pointer.

It reads types only, so it does not depend on `--target`. It does not yet re-evaluate `size_of` constants under a 4-byte pointer, or compare `#foreign` integer widths with the C aliases.

### needless_bool
A trailing `if c return true; return false;` is left alone when an earlier guard in the block also returns a literal.

### needless_continue
An unlabelled `continue` that ends a `for` or `while` body, or ends a branch of an `if` that is the body's last statement.

### neg_cmp_float
Every comparison with a NaN is false, so `!(a < b)` is true for NaN where `a >= b` is false.

### neg_multiply
Signed integers and floats only, and only the literals `-1` and `-1.0`.

### no_effect
An expression statement containing no call. The editor offers the likely intent: `==` becomes `=`, `x + 1;` becomes `x += 1;`, a procedure name gets `()`, and any other statement is removed.

### note_ends_with_separator
A plain note (not `@"..."`) whose text ends with `,` or `;`. The punctuation is part of the note, so it no longer ends the parameter list or statement; the editor offers a space before it.

### platform_leak
Code meant to build everywhere that imports a module asserting an operating system it is not built for (`#assert OS == .LINUX || OS == .MACOS` in `POSIX`). The problem shows up only when someone builds for that system.

### pointer_into_resizable
A resizable array that outgrows its storage gets a new block and frees the old one, so a pointer taken into the old block dangles. It uses the [lifetime engine](#lifetime-rules). `pointer_lifetime` also covers removals and moves.

By default it reports growth that happens on every path. Strict mode also reports growth on one branch:

```jai
first := *names[0];
if verbose  array_add(*names, "grace");
print("%\n", first.*);   // strict: `first` may outlive the storage it refers to
```

See [Must and strict](../book/memory-safety.md#must-and-strict) for the full example and output.

### pointer_lifetime
@experimental. Off by default (`-W pointer_lifetime` turns it on). The successor to `pointer_into_resizable`. It follows the checked control flow, so it sees every branch, loop, `defer`, labelled jump, `#if` choice and macro expansion the compiler took, per polymorphic instance.

It fires only when every path to a use of `p := *xs[i]` passes a call that grows `xs` after `p` was taken. The linter infers what a procedure does to its arguments from its body and the bodies it calls (through allocator calls, wrappers and recursion). So `push :: (s: *Stack, v: int) { array_add(*s.items, v); }` counts as growing `s.items` with no note. A call grows only if it does so on every path that returns. One that grows only when out of capacity is a "may", which strict mode reports. `@GrowsArray` still works as a stated contract.

When the growth is several calls deep, the finding lists the chain (up to seven calls, eliding the middle). A path that re-takes the pointer, replaces `xs`, or runs inline assembly makes the use unknown, and unknown is quiet. The finding points at the use, with labels at the derivation and at the last invalidating call on each path:

```
12 |     p := *xs[0];
   |          ------ pointer derived here
14 |     grow(*xs);
   |     --------- `xs` storage invalidated here
15 |     sink(p);
   |          ^ pointer used here after its storage was invalidated
```

The pointer is followed through copies: other locals, struct fields, pointer arithmetic, casts, and views or strings made from the array (`v: []int = xs;` then `v.data`).

- `*outer[0].inner[0]` points into the inner array, so growing `outer` leaves it alone.
- `*outer[0].inner` points into `outer` and is invalidated.
- A `@GrowsArray` call that returns a pointer into its argument (`p := array_add(*xs);`) counts as a fresh derivation.
- Reading `v.count` or replacing `v.data` after growth is not a use.

Anything reached through a pointer the lint can't resolve is unknown, so it stays quiet. That covers a heap field a callee could rebind, an overlapping union field, and a struct passed as a different struct type with `cast(*B) *a` whose member has no twin of the same type at the same byte offset. A callee that keeps or writes through a pointer argument in a way the lint can't follow makes only that argument unknown.

`JAILINT_LIFETIME_STATS=1` prints per-file counts of bodies analysed and why others were skipped.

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
A file belongs to a module when it or a directory above it holds a `module.jai`, with no `tests` or `test` folder in between (those hold programs that use the module).

### push_in_static_if
`#if` adds no scope, so `push_allocator(a);` directly in an `#if` or `#else` arm lasts to the end of the enclosing block or procedure, not the arm.

### range_past_count
Ranges include their end. Quiet when the body mentions `xs.count` (it may guard the index).

### redundant_alias
A narrow style rule, so the fix never changes behaviour. All of these must hold:

- The two statements are adjacent with nothing (not even a comment) between them.
- The first name appears exactly twice in the body.
- The types are identical.
- No `#insert`, `using`, notes or flags are involved.

### redundant_cast
Aliases like `c_long` differ per platform, so the value must be declared with the same type spelling.

### redundant_deref
Fires when a member is taken from the dereference of an expression whose type is a pointer to a struct or union.

### remove_in_for
The loop steps past the element moved into the removed slot. Fires when a removal at the cursor reaches the loop's step on every path. `break`, `return` or writing the index yourself stops it. Removal inferred through a wrapper counts.

### returned_local_address
Covers locals, by-value parameters (the copy is the callee's), `for` variables and views of local fixed arrays, through copies, fields and `Any`. Literals the compiler keeps alive are fine.

### reversed_range
Counting down is `for < i: 0..10`. The fix changes behaviour, so it is editor-only.

### self_assignment
Not auto-fixed: the slip may be on the other side.

### shadowed_it
`row := it;` before the inner loop is the usual idiom and is not reported.

### shadowed_local
A variable declaration (`name := ...`, `name: T`) in a nested block, loop body or `case` body whose name is a parameter or a variable declared earlier in an enclosing block of the same procedure.

### shift_overflow
The result is `0` (or `-1` for `>>` on a negative signed value) whatever the operand holds, and the compiler accepts it.

### single_case_switch
One case of one value, plus at most a default case.

### string_literal_write
Literals are read-only and equal literals share storage, so the write is a runtime error (interpreter) or a crash (native).

### temp_storage_escape
Off by default: handing back a temporary string from a helper is a common, documented convention. Fires when temporary memory is kept past a reset or a restored mark (`auto_release_temp`) that frees it. Values baked at compile time are copied out, so a `tprint` in a constant is fine.

### todo_marker
A marker is `TODO`, `FIXME`, `XXX` or `HACK` in capitals, standing alone (`TODO:` and `(FIXME)` count. `todo`, `TODOS` and `AUTODOC` do not).

### too_many_arguments
Every parameter counts, defaulted, baked (`$T`) and variadic ones included.

### unchecked_directive
Each `#no_abc`, `#no_aoc` and `#asm` needs a comment on its own line or the line just above.

### unclosed_resource
A local that an `@Opens` call acquired something for, and that nothing closes.

### uninit_read
The first mention after the declaration, in the same block, decides. A write anywhere (even inside an `if`) ends the check, so only straight-line reads are reported.

### union_read
Off by default. The repository turns it on for `stdlib/**` outside tests. A union records nothing about which member was written last, so a read is only as safe as the code around it. A read of `v.m` counts as checked when it is:

- inside an `if`, `while`, `ifx` or `switch` whose condition reads another member of `v` (the tag) or passes `v` to a call (`if is_table(v)`), or after an `&&` or `||` whose left side does;
- after an earlier `if` or `assert(...)` on the tag in an enclosing block (`if v.kind != .TEXT return "";`);
- after the procedure assigns `v` or a place inside one of its union members, declares `v` with a value, or takes `*v` (`XNextEvent(display, *event)` fills it): a pun such as `b.f = x; return b.u;` is deliberate;
- in memory reached through a pointer parameter of a `#c_call` or foreign procedure (`info._sifields._sigfault` in a signal handler): the caller filled it, so no member was written last in view;
- of the union's common initial sequence: fields every struct member begins with, as in C event unions (`event.type`, `event.xany.window`). Such a member also serves as the tag. Fixed arrays (padding) are not compared, and two plain members of one type share nothing.

The help names the likely tag: the field the union's members all begin with when there is one (`e.type`, or `p.pong.id` when only struct members share it), else the holder's first enum or integer field outside the union.

Tagged unions are not reported. The check is by shape, so testing the wrong tag value still counts. A helper whose caller checks the tag states it with an `assert` on its first line. A binary-format view that is read as more than one member at once takes an `allow` with the reason.

### unknown_allow
A name in a line comment's `allow(...)` or `allow-file(...)` list that is not a rule, a category or `all`.

### unnecessary_force_cast
`,force` reinterprets the bits of a number as a float (or back) or of an aggregate as another of the same size. It also skips the range check a plain cast makes when it narrows an integer.

### unnecessary_semicolon
An empty statement in a block, a `case`, a procedure body or at the top level of a file.

### unpaired_lock
A statement-level call of a `@Locks` procedure with an argument (`lock(*state.mutex);`) at the top level of a procedure body, followed by a path that reaches a `return` or the end of the body without an `@Unlocks` call on the same first argument or a `defer` of one.

### unreachable_declaration
Off by default. Judges a program's own top-level declarations by following uses from its roots, the programs `jailint` compiles (entries, tests, benches, build files, examples). A file several programs share is reported only when none uses the name. Quiet when the program did not compile cleanly. A module's exported names are never reported. `#run`, `#if`, notes, `#program_export` and the entry point are roots.

### unreadable_literal
Off by default: the standard library alone has thousands of such constants.

### unsigned_range_end_minus_one
Ranges include their end, so `0..n-1` visits the `n` indices below `n`. With an unsigned `n` of `0` the end wraps around (or stops the program with overflow checks on) instead of giving an empty loop.

### unused_import
Unnamed imports count as used when any lookup went through them, or (as a guard for unchecked code) when the module's files mention a name it exports.

### unused_note
Off by default. A note counts as read when compile-time code of the check loaded, copied or compared equal its text ([note readers](../compiler/note-readers.md)). These notes are not reported:

- notes the compiler reads;
- the [declaration notes](#declaration-notes);
- the notes `jacket test` and the native library build read (`@test`, `@native`);
- `@jailint_allow`;
- notes in a check that did not finish or ran no compile-time code (untrusted).

A note in a file several programs load counts as read when any of them read it.

### unused_parameter
`jaic` reports this rule too, from what its own compile recorded; `jailint` runs the same check.

Only for procedures whose every caller is in view: named, only called (never taken as a value), called at least once, not overloaded or exported, and with no `#c_call`, `#foreign`, `#expand` or notes.

### unused_private_declaration
A procedure, struct, enum, constant or variable declared after `#scope_file` whose name appears nowhere else in its file. Mentions in its own declaration do not count, so a procedure that only calls itself is unused. Mentions in code an `#if` left out do count.

### unused_result
Procedures declared with `@UseResult` (many in `Basic`, `String` and `Math`). A program's own `trim` is left alone unless it carries the note.

### unused_suppression
A name in a `// jailint: allow(...)`, `allow-file(...)` or `@jailint_allow(...)` that no finding was silenced by, reported on the name (or on the whole note).

### unused_variable
`jaic` reports this rule too, from what its own compile recorded; `jailint` runs the same check.

A name that appears anywhere else in its block is never reported (this covers `#if`-excluded code and `#asm`).

### use_after_free
A pointer read after every path to it freed its storage: `free(p)`, `array_free(*xs)` then `xs.data`, a wrapper that frees, a `defer` that already ran. See [lifetime rules](#lifetime-rules).

### useless_format
Fires on a call of a procedure noted `@FormatsToString` (the library's `tprint` and `sprint`) whose format is exactly `"%"` and whose single value is a `string`.

### useless_resizable
A resizable array allocates and has to be freed. A handful of elements known up front fit in a fixed array on the stack (`parts: [2] string`).

### using_pollution
A `using x;` statement, `using x: T;` declaration or `using` parameter whose struct has a member with the same name as something already in scope: a parameter, a visible variable, a top-level non-procedure non-type declaration of the file, or a member from an earlier `using` in the procedure. The struct's members are its own and those of the structs it `using`s, through a pointer too. `using,only(...)` and `using,except(...)` lists narrow them. The other filter forms are skipped. A member named `_` or with no name is ignored, as are macros (`#expand`). No fix. Off by default: structs often share common member names like `x` or `name` with variables around them, and the program is fine.

### wrapping_constant
A constant takes the other operand's type, so the first divides `-41` by `h`.

### zero_ptr
Only `cast(*T) 0` (also `0x0`) without cast modifiers.

### Left out on purpose

- `never_loop`, `collapsible_if`, `needless_return`, `redundant_else`, `manual_swap`, `len_zero`, `cmp_null` and `nonminimal_bool` are idiomatic or no better in Jai.
- `cast_possible_truncation` and `cast_sign_loss` are covered by `lossy_xx`.
- `out_of_bounds_indexing`: the compiler checks constant indices.
- `suspicious_assignment_formatting`: `jaifmt` normalizes it.

## In editors

Diagnostics carry the rule as `code` and link to its `### <rule>` section above. `deny` rules are errors. Settings come from the `[lint]` table of the nearest `jacket.toml` ([language server](../compiler/language-server.md#lints-and-quick-fixes)).

## Changing it

### What a lint run does

- **Plan** (`driver/plan.rs`). Paths become `.jai` files: a named file is itself, a folder is the files under it that `exclude` and git ignore rules leave in. A module is compiled by importing it from an empty program so every procedure is checked. A file that a module `#load`s is compiled as part of it. Only the listed files are reported.
  - A file under an import folder (the standard library, say) is a module unless it sets program parameters, `#import "M"()(X = 1)`. Only a workspace's main program may, so such a file (a test beside its module) is compiled as its own program (`project::sets_program_parameters`, used by `resolve_root`). A `module.jai` is always a module. A module in a `modules` folder (`tests/modules/Facade`) finds the modules beside it (`project::module_of`).
  - A directory scan leaves out files marked `// test: compile_fail`, `should_fail` or `xfail`, and every `tests/compile_fail/*.jai`, so negative fixtures aren't reported. Name the file to lint it.
  - A file whose `// test:` header restricts where it runs (`only(.WINDOWS)`, `skip_on(.MACOS)`, `mode =`, `interp_only`, `native_only`) is compiled for the nearest system that passes the notes (the host's first), not the system being linted for. A file no system the compiler can target passes (`only(.WINDOWS) only(.WASM)`) is left out of a directory scan and, when named, compiled on the host. A note that doesn't parse (an unknown target) is ignored and reported once as `warning[lint-test-note]`. Notes are read once per run (`FileNotes` in `driver/plan.rs`), and `jaic::test_notes::TargetNotes` makes the decision, shared with `jacket test` (`driver/marked_target.rs`).
  - Entry selection is in the CLI. `driver/lint_root.rs` uses the actual child compilers rather than reconstructing their parameters. Root planning is in `driver/plan.rs`. A file passed alone finds its context through `jaic::project::loading_module`.
- **Compile** (`driver/compile.rs`). The same lint compile the language server uses, with lint facts on (`IdeFacts::lint`): expression types, constness, cast types and what each name resolved to. Compile-time code runs sandboxed ([limits](../compiler/compile-time-limits.md)). Roots of one run share parsed files (`SharedParseReuse` in `RunCaches`, keyed by path, file id and text, so the standard library is parsed once) and resolved paths. The binary uses mimalloc (`main.rs`), because with the system allocator parallel roots waited on each other. `tests/shared_parses.rs` checks that shared roots report what each reports alone.
- **Lint** (`lib.rs`, `driver/lint_root.rs`). Re-parse, build suppressions, run each enabled rule. Where the compiler did not look (an `#if` branch left out, a failed body), rules fall back to text and stay quiet.
- **Compiler warnings** (`compiler_warnings` in `driver/lint_root.rs`). Each compile's warnings in the files it owns become findings named by their code, at the levels of `Config::compiler_level`, with the compiler's suggestions as help lines and the first one's edits as the fix. Only the command line adds them. The language server already shows the compiler's diagnostics.
- **Leak pass** (`driver/leak.rs`, only with `platform_leak`). Portable roots are compiled again for every target system, and the imports and failed asserts are traced.
- **Fix** (`fix.rs`). `--fix` applies non-overlapping machine-applicable fixes and re-lints, up to 5 passes. A fix that removes a statement goes through `Cx::statement_removal`, which keeps the `;` of a statement that is the whole brace-less body of a loop, `if`, `defer` or `#if` arm, so the file still parses.
- **Metaprogram operands.** Style rules that exclude `#code`, `#run` or `#insert` operands use `Site::in_code_operand` (`crates/jaic/src/meaning/site.rs`). It indexes ownership in the full source before procedures are collected separately, and `redundant_alias` and `unused_variable` share it. Ordinary procedures called by `#run` stay eligible. Keep the lookup and the `rules/accuracy.rs` regressions together when extending source traversal.

Glob patterns: the definition is `PathPattern` in `crates/jacket-config/src/pattern.rs`. The formatter has its own matcher in `stdlib/Extensions/Jai_Format/config.jai`. Both run `tests/glob/cases.txt` (`pattern<TAB>path<TAB>match|nomatch`), so add a case there when changing either.

Each rule's source (`crates/jailint/src/rules/<rule>.rs`) opens with a doc comment saying exactly when it fires, and `tests/lint/<rule>/` has its `bad.jai` and `good.jai`. A test requires a `### <rule>` section in this page, because editors link to the anchor. The reference page is generated by `lint_reference`, and `jailint::rule_url` builds the link.

### Lifetime engine internals

- Temporary-origin queries memoize shared value branches by value and traversal depth. This keeps the existing depth bound and avoids exploring the same branches twice.
- The rules share each procedure's lowered CFG. The first rule to ask builds it, and the rest of that file's rules reuse it.
- A candidate's dataflow starts at the candidate and stops past the last block that reads one of its cells. The work for a long procedure grows in line with its length rather than with its square.
- A task token or temporary storage makes the states before the candidate matter, and those candidates sweep the whole procedure.
- Repeated address-of on one place is one definition, however many times the body writes it.
- `JAILINT_LIFETIME_STATS=1` prints a `lifetime-cfg-build` line for each CFG built and the `sweep_blocks` total of dataflow blocks visited. `tests/lifetime_scaling.rs` holds that total to linear growth.

### Lint reuse in the language server

The language server lints a file again after every edit. When the compile changed only by replacing procedure bodies (`Compiler::ide_replace_body`), the next pass over a file reuses the findings of procedure-scope rules in each top-level statement that cannot have changed (`crates/jailint/src/reuse.rs`). `ProgramSummaries`, which the server keeps for the compile, holds what each pass kept: the text, the statements with the procedures declared in each, the findings before suppressions, the settings and the summaries' version.

A statement's findings are reused when all of these hold:

- the settings (configuration, levels, `complete`, entry), the number of the compile's procedures, the number of top-level statements and the text between statements are the same as last time;
- the statement's text and its procedures are the same;
- no procedure of it has a lifetime summary that changed besides its spans since the pass (`Summaries::changed_since`; an update records which summaries changed, a full build changes all);
- it declares no macro and not the program's entry point, unless nothing changed at all;
- every offset of its kept findings (range, secondary labels in the file, fix edits) lies in a reused statement or between statements, so it can be moved to the new text.

Procedure-scope rules skip reused statements (`Cx::checks`, set while such a rule runs). Their findings there are the kept ones, moved. File-scope rules and suppressions run as before. Debug builds lint every file that reused findings again without reuse and assert the lints are equal. `jailint::statements_reused` counts reused statements. The test `compile_time_lints::a_body_edit_reuses_the_lints_of_the_other_procedures` checks that an edit reuses some.

A new rule input that an edited body can change for another statement (a fact aggregated over bodies) makes the rule file-scope, or needs a condition in `Kept::reuse`.

### Adding a rule

1. Create `crates/jailint/src/rules/<name>.rs` with a doc comment (what, why, exactly when), `pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>)` and `pub(crate) const INFO: super::RuleInfo` (name, default level, summary, scope).
   - The scope is `Scope::Procedure` when a finding inside a top-level statement depends only on that statement's code, the compiler's facts about it, declarations, settings and the lifetime summaries of its procedures. Such a rule iterates `cx.checked_procs()` (or filters with `cx.checks(offset)`) instead of `cx.procs`, and the language server reuses its findings in statements an edit did not touch ([lint reuse](#lint-reuse-in-the-language-server)).
   - A rule that counts uses across bodies, follows callers or reachability, or reads text outside its statement is `Scope::File`.
2. Add `<name>` to the `rules!` list in `rules/mod.rs`. The editor schema build reads the same list.
3. Add `tests/lint/<name>/bad.jai` and `good.jai` (whole programs with `main`), then run `INSTA_UPDATE=always cargo test -p jailint` and read the output.
   Also add `example.jai`, the 5 to 15 line program the rule's page shows: realistic code with exactly one finding of the rule (the test enforces it, and writes `example.snap`). `example-fixed.jai` is the same code fixed, and must produce nothing. An `example.toml` (a `jacket.toml`) holds settings the example needs, such as a lower `max-complexity`. The page embeds the code and `example.snap` when the reference is generated, so the diagnostic is never typed by hand. An off-by-default rule is linted with itself enabled.
4. Run it over the repository and the upstream corpus with `-W <name>` and check every hit. A rule that is sometimes wrong costs more trust than it earns.
5. Add a `### <name>` section above, then regenerate the reference: `PYTHONPATH=tools python3 tools/generators/generate_reference_docs.py`.

Inside a rule:

- `cx.procs` lists bodies. Trust facts only for `p.clean` / `p.typed()`.
- `cx.ty`, `cx.constant`, `cx.entities(span)` and friends read facts ([IDE facts](../compiler/ide-facts.md)).
- `cx.mentions` is the textual guard for unchecked code.
- A fix is byte edits. Mark it `machine_applicable` only if it cannot change behaviour and the result still compiles.
- New facts go in `IdeFacts` (`crates/jaic/src/ide/facts.rs`) behind `lint`.

Gotchas:

- Facts are recorded only for files under the root's directory.
- A body that failed in any polymorph instance is not clean. Rules that only read recorded facts (`unused_variable` and those gated on `ProcSite::typed`) still run on it: the statements before the failure have their facts, and the rest have none, so nothing is reported from a type the compiler never found. A variable whose own declaration failed to check (`x: int = "text";`) is declared as a stand-in and is not reported either (`IdeFacts::failed_locals`).
- A metaprogram needing a foreign call the sandbox lacks stops there. Only what compiled is linted (`-v` shows the root).

`jailint` builds on `crates/jaic` (parser, checker with lint facts, sandboxed host), and `crates/jai-language-server` depends on `jailint`.
