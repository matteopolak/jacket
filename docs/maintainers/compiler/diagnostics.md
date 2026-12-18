# Diagnostics: errors, warnings and runtime failures

Every message `jaic`, `jailint`, `jaifmt` and `jailsp` show: compile errors, warnings, lints, runtime check failures and command-line mistakes. This page is the style guide and the map of how they are produced.

```
bounds.jai:4:5: error[runtime-error]: runtime error: array bounds check failed: index 3 is outside an array of 3 elements
note: call stack (innermost first):
    `get` at bounds.jai:4
    `main` at bounds.jai:9
help: valid indices are 0 up to the array's count minus one; check the index or the array's length first
```

## Style guide

Say what is wrong in the user's terms, point at the user's own code (the wrong argument, not the whole call), and add a `help:` with a concrete fix, or a `note:` with the why.

- Layout: `error[code]:` / `warning[code]:`, location, snippet, `note:`, `help:`. Only the headline carries the code.
- Start in lowercase, no trailing period. Extra sentences go in separate `note:`/`help:` lines.
- Quote names, types and code with backticks: ``unknown identifier `countr` ``.
- A help that is a code change is a `Suggestion` (`with_suggestion`, `with_replacement`); advice is `with_help`.
- Prefer things the user can type (`-import_dir ../libs`, `#import "Basic";`). Keep internal names out (`__` procedures, `name#N` suffixes).

## Diagnostic types and codes

- One type, `Diagnostic` (`jaic-syntax`), serves every tool: a `code`, severity, span, message, label, notes, help lines and suggestions. Severity comes from the code.
- Every code is defined once in `crates/jaic-syntax/src/diagnostics/catalog.rs` with a summary, an optional `explain` and `example`. `Code::TypeMismatch` in Rust is `error[type-mismatch]` for users, `-A`/`-W`/`-D` and `jacket explain`.
- Lint rules are in the registry (`jaic::lints`; see [jailint](../../tools/jailint.md)); the compiler warnings that are rules, `deprecated_use` and `unreachable_statements`, are named in snake_case and keep their old kebab-case names as `former`. Rejected constructs have fixed names.
- `-A <code>` hides a warning, `-W` warns (default), `-D` makes it an error; `-D warnings` works on the group of warnings; the last flag wins. A flag can name any rule in the registry, a category or `compiler`. `jaic` reads `[lint]` levels (`[lint.rules]`, `[[lint.overrides]]`) from the `jacket.toml` nearest the main file under the flags, and `// jailint: allow(...)` comments silence a warning like a lint finding.
- `jacket explain <code>` prints a code's text; with no argument it lists all codes.
- A `Suggestion` is one fix as edits, read by the CLI, quick fixes and the playground alike. Fix previews compare the edited line contents: unchanged lines are omitted, equal-length replacement hunks show `~`, removed lines show `-`, and added lines show `+`. A branch removal that starts after the preceding statement therefore shows only the removed branch. Line-ending-only edits keep a `~` preview of the touched lines.
- Secondary labels (`with_secondary_label(span, text)`) mark other places that explain the error, such as where a pointer was taken. They render as `---` underlines in the same snippet as the primary span, even in `plain`; editors show them as related information. Notes stay `note:` lines.
- Suggestions and secondary labels share one optional box (`Diagnostic::details`), so a parser `Result<_, Diagnostic>` stays small. Read them with `suggestions()` / `secondary_labels()`; `clear_suggestions()` drops fixes and keeps labels.
- Rendering (`render.rs`, one renderer for all tools): `plain` when not a terminal (stable; tests match it), `ascii`, `unicode`, and `msvc` for `-msvc_format`. `jailsp` and the playground always use plain.
- File names in messages go through `jaic_syntax::display_path`: relative to the directory the tool started in (`set_display_base`) when the file is inside it, else `<stdlib>/Basic/arrays.jai` for a file of the active standard library (`set_display_stdlib`, called by `jaic`, `jailint` and `jailsp` with the root they resolve), else `<folder>/Json/module.jai` for a file of another module search folder (`set_display_modules`, called by `jaic`), else relative when up to two levels above the directory, else the absolute path. A standard library under the working directory therefore shows relative. The renderer wraps each file name in an OSC 8 link to the absolute `file://` path when `render::init` found a terminal with colour in a block or compact layout (`hyperlinks_with`); the MSVC layout, pipes and `NO_COLOR` get the bare name. A report section for a file other than the primary one is headed by that file's topmost label, since its lines print in source order. The JSON and LSP file fields keep full paths. Native crash reports from compiled `#run` programs still strip only the build directory.
- Warnings print before any error and do not change the exit status unless denied. Format strings are checked against argument counts for print-like procedures.
- Runtime failures: the interpreter returns a `Trap` with the unwound frames, and `trap_diagnostic` makes the innermost user frame the location. Wording lives in `ir::check_message`, keyed by `ir::CheckReason`, and executables print the same text.
- A fault inside foreign code run by `-interp` or `#run` is caught by a signal handler (`interp/crash.rs`) that prints the call and exits 121. Wild-pointer loads in compile-time code are caught by `interp/guard.rs` (macOS arm64, Linux x86-64/arm64).
- An error found while expanding an `#expand` macro is reported at the macro call, with a note `in the expansion of `name`` at the place in the macro body (`at_macro_call` in `sema/calls/macro_expand.rs`). Nested expansions end at the outermost call. Errors in the arguments keep their own place. A macro that returns from its caller (`` `return ``) into a procedure that needs a value gets a `help:` saying so.
- Code lexed or parsed from a substring (string interpolation) remaps spans afterwards; remap secondary labels too (`map_secondary_spans`).
- Command-line mistakes are diagnostics with the codes `cli-usage` and `cli-failure`, with closest-match suggestions.
- A call that no overload takes ends its message with the count (`no overload of `f` matches these arguments among 5 overloads`, `no `operator ==` for `Foo` and `u8` among 14 overloads`) and notes at most three candidates, each with why it nearly matched: a pointer level apart (`*T` given, `T` wanted, or the reverse), a number type, an `#as` base that would match, one argument more or fewer, a named argument the overload lacks or needs, or a literal member that does not fit. Candidates that miss by more get no note. Procedure calls, operators and `for_expansion` share one ranking (`sema/calls/near_miss.rs`). A single procedure keeps its `in call to` message.
- A type mismatch that names two types printing the same (two copies of a module each declare `Vec2`) gets a note at each declaration, so its file and line print like any location: call arguments, assignments, initializers, returns, struct fields and array elements (`type mismatch`), operands, casts and conversions. Any diagnostic that names two types calls `with_declaration_notes` (`sema/calls/cost.rs`) with a role for each. It looks through pointers and arrays and covers structs, enums and distinct types.
- `Types::name` shortens long string arguments of polymorphic structs; `Types::full_name` keeps them.

### Build warnings

Warnings about the build as a whole have no source location. They take `-A`, `-W` and `-D` like the rest.

| Code | When |
| --- | --- |
| `unapplied-build-profile` | a build profile changed a setting, workspaces wrote output, and none of them received the profile through `apply_build_profile` ([build profiles](../../tools/build-profiles.md#the-builds-settings)) |

### Exit status

`jaic`: 0 success (`-interp`: the program's own status), 1 compile, runtime, build or link error, 2 command-line mistake, 3 no `main`, 120 memory limit (`JAIC_MEMORY_LIMIT`), 121 native crash under the interpreter, 101 internal error. `jailint`: 1 for a `deny` finding, 2 for a command-line or `jacket.toml` mistake. `jaifmt`: 1 when `--check` finds files that would change.

## Adding and changing diagnostics

- New diagnostic: add a variant in the right catalog area (name the problem, not the message), build it at the narrowest span the user wrote, add help or notes. A test must name the code.
- Code never matches message text: sema and editors react to `Diagnostic::code` and `data` (`Data::Scope`, `Data::Module`). Rewording is free, but update tests that match text (`tests/corpus/manifest.json`, `parser/tests.rs`, CLI and language-server tests).
- Renaming or removing a code deletes the old name everywhere; `-A`/`-D` report it as an unknown code.
- New runtime check: an `ir::CheckReason` variant with wording in `ir::check_message` (and `runtime_support_check_failed`), raised with `Interp::check_trap`. Helps key off `Trap::kind`.
- Lint findings carry labels as `Finding::secondary`; `jailint` maps spans in generated `#insert` code back to the insert site and shares the file text (`SecondaryLabel`).
- When removing a statement, include its indentation and line ending only if that line contains no other code or comments. For example, removing standalone `x = x;` removes the line; removing `x = x; // keep` preserves the comment. Keep CRLF line endings intact.
- The plain layout must stay byte-for-byte stable (`tests/lint/*/bad.snap`). Tools call `render::set_style(detect(choice))` once.

## Colour and layout

- `--color auto|always|never`; `NO_COLOR`; `CLICOLOR_FORCE`/`FORCE_COLOR`; `TERM=dumb` (plain, no colour).
- With colour on, the Jai code under an error, warning, note or help is coloured by token: keywords and directives magenta, types cyan, strings green, numbers and `@notes` yellow, comments grey. Names stay uncoloured. Each line is read on its own, so a block comment that began on an earlier line is not known to a later one. `jaic_syntax::highlight` splits the code; the docs site colours code with the same pieces.
- `JAIC_DIAGNOSTICS=plain|ascii|unicode` forces a layout; a UTF-8 locale or `WT_SESSION` picks `unicode` on a terminal.

## Related code

`similar` (line-sequence comparison), `diagnostics.rs`, `diagnostics/catalog.rs`, `render.rs`, `suggest.rs`, `sema/suggestions.rs`, `sema/trap_report.rs`, `interp::Trap`, `stdlib/Runtime_Support/module.jai`.
