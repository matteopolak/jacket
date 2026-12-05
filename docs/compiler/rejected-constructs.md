# Unsupported constructs

Some forms are not supported. Each one is an error with a code of its own and a help line that names the supported spelling. The error appears in the program and in imported modules alike.

```
error[address-of-macro-constant]: `x` is a constant here, and a constant has no address
help: copy it first: `copy := x;` and take `*copy`
```

## The list

| Code | Not supported | Write instead |
|---|---|---|
| `declaration-hides-import` | a program declaration named like something an import exports (`errno: s32;` beside `#import "Sys"`); procedures are exempt | rename it, or import the module under a name; a procedure of the same name is fine, and so is a `#scope_file` declaration |
| `namespaced-for-expansion` | `for x` over a type whose `for_expansion` only its module's namespace holds; a visible `for_expansion` for other types does not hide it | `using HT;` or a plain `#import` |
| `place-directive` | `#place a; b: T;` | `#overlay(a) b: T;` |
| `loose-enum` | `Enum.loose` as a type | the enum's integer type, and `cast(Enum)` |
| `foreign-library-directive` | `#foreign_library`, `#foreign_system_library` | `#library`, `#system_library` |
| `unnamed-library-directive` | `#library,link_always "x";` without a name, outside a static `#if` | `lib :: #library,link_always "x";` |
| `ifx-then-semicolon` | `#ifx c then a; else b;` | `#ifx c then a else b;` |
| `address-of-struct-literal` | `*T.{..}` | `*(T.{..})` |
| `float-exponent-without-fraction` | `1e20` | `1.0e20` |
| `struct-align-directive` | `S :: struct #align 64 { .. }` | `member: T #align 64;` on the first member |
| `for-over-array-literal` | `for x: .[1, 2, 3]` | `for x: s64.[1, 2, 3]` |
| `struct-literal-as-dynamic-array` | `a = .{}` where `a` is a `[..]T` | `a = type_of(a).{..}` |
| `target-features-directive` | `#target_features "avx2"` on a procedure (a warning) | remove it |
| `push-context-without-block` | `push_context ctx run();` | `push_context ctx { run(); }` |
| `main-returns-value` | `main :: () -> s64 { return 1; }`; the integer is the exit status, and any other result is an error | `main :: () { exit(1); }` |
| `caller-location-outside-default` | `loc := #caller_location;` in a body | `#location()`, or take it as a parameter default |
| `multi-value-in-code-argument` | `f(#code { a, b := 1, 2; })` | separate declarations, or bind the code to a name first |
| `spread-with-other-varargs` | `f(first, ..rest)` | collect into one array: `f(..all)` |
| `exists-on-expression` | `#exists(S.Soa(Item, 3).member)` | name the type first, then `#exists(Packed.member)` |
| `procedure-cast-to-integer` | `cast(u64) some_procedure` | `cast(u64) cast(*void) some_procedure` |
| `address-of-macro-constant` | `*x` in a macro whose parameter the call binds to a constant | `copy := x;` and take `*copy` |
| `positional-literal-defaults` | `.{1, 2}` for a struct whose trailing members have defaults | `.{1, 2, 7}` or `.{a = 1, b = 2}` |
| `bare-procedure-type` | `Callback :: (s32) -> s32;`, a procedure type as a constant's value; parameter, field and return types, casts and `#type` aliases are unaffected, and so is a bodyless `#entry_point` declaration | `Callback :: #type (s32) -> s32;` |
| `note-with-spaces` | `@skip_on(.MACOS, reason = "x y")` (a warning) | a note without whitespace: `@range(1,64)` |
| `deprecated-backtick` | `` `return ``, `` `defer ``, `` `push_context,defer_pop `` or `` `name `` in a macro (a warning, in the program's own files) | `return,invoker`, `defer,scope(caller)`, `push_context,defer_pop(caller)`, `caller.name`; `jacket migrate` rewrites them |

`declaration-hides-import` is rejected whether or not the declaration is used. The check covers the program's own files only, because a library's clash with its own imports is its author's to resolve. A namespaced import never clashes. See [procedures](../language/procedures.md) and [scoping](../language/scopes.md).

## How a construct is rejected

- The parser records constructs it can read by spelling (`note_lenient`). `report_parsed_leniencies` turns each into a rejection when the file is declared.
- The checker rejects in the places where it once took a lenient path: member lookup for `loose`, `for_expansion`, operator and identifier lookup, and the sweep for declarations that hide imports.
- `Compiler::reject` records the error without stopping the pass, so one run reports every occurrence. `finish_program` then fails with the first one.
- A rejection recorded in speculation that is rolled back, such as an overload that did not fit, is dropped with it.
- `note-with-spaces` is a warning in every module, and the note keeps its text.
- `deprecated-backtick` is a warning for the program's own files and is silent in libraries, whose authors migrate them.
- `#target_features` stays a warning for the program's own files and is silent in libraries. The standard library's SIMD dispatch uses it.
- Other rejected forms are documented elsewhere: `implicit-narrowing` ([casts](../language/casts.md)), `ambiguous-procedure-value` ([procedures](../language/procedures.md)), `shadows-builtin-type` ([declarations](../language/declarations.md)), and the reserved words (`parse-keyword-declared`, [parser](../compiler/parser.md)).

## Changing it

- A new rejection: add a code to the catalog (`diagnostics/catalog.rs`, severity `Error`). Then either call `Compiler::reject` where the construct is checked (`sema/calls/lenient.rs`), or record it in the parser with `note_lenient` and describe it in `report_parsed_leniencies`. Add a row to the table above.
- Rejecting inside speculative checking (overload resolution, branch sketches) loses the error with the rollback. Record it where the choice is final.
- Tests: `crates/jaic/tests/rejected_constructs.rs` has one test per code and checks that the same text in an imported module is rejected too. `tools/ci/check_diagnostics_covered.py` needs each code named by a test.
