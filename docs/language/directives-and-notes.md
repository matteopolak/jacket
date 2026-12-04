# Directives, notes, `#must` and `#discard`

Source markers change how a declaration or statement is treated. They are directive suffixes (`#run,stallable`), `#assert`, `#program_export`, `#must`, `#discard`, `#target_features` and `@notes`.

## Directives

- A suffix is written `,name` or `,name(expr)` after a directive: `#run,stallable`, `#insert,scope(x)`. `#run,stallable` behaves like `#run` {#note.1}.
- `return` and `defer` take suffixes the same way: `return,invoker` and `defer,scope(s)` ([macros](macros-and-custom-iteration.md#macros)).
- `#scope_caller`, `#scope_current`, `#scope_ident(x)`, `#scope_parent(s)` and `#scope_make(s)` name scopes as `Scope` values, and `#scope_bind(s)(names)` adds names to one ([scopes](macros-and-custom-iteration.md#scopes)).
- `#assert cond "msg";` and `#assert(cond, "msg");` both take an optional message {#note.2}. A failure is reported at the condition {#note.3}.
- A `#assert` whose condition holds a braced body, as in `#assert #run -> bool { ... } "msg"`, needs no `;`. Any other `#assert` does {#note.13}.
- `#program_export` keeps a procedure as a root even if nothing calls it {#note.4}. It sets the native symbol name to the string you give it, or to the procedure name {#note.5}.
- `;` alone is an empty statement, so `if answer ;` is valid {#note.12}.

## Notes

A note is `@` plus every character up to whitespace: `@short=j`, `@range(1,64)`.

- A touching `;` or `{` belongs to the note, so member notes go after the semicolon: `a: int; @tag`.
- A note with spaces is written whole as a string: `@"help(\"two words\")"`. Spaces inside a plain note's parentheses build with the warning `note-with-spaces`.
- `@"?text"` is one string note.

Notes are stored, never interpreted {#note.11}:

| Where | Read from |
|---|---|
| after a struct member | `type_info(T).members[i].notes` {#note.7} |
| on a struct or union (`S :: struct @thing {`) | `type_info(S).notes`, `Code_Struct.notes` {#note.8} |
| on an enum (`enum_flags @Hi {`) | `Code_Enum.notes` only {#note.9}; `Type_Info_Enum` has no notes {#note.10} |

The compiler reads these notes on procedures:

- `@PrintLike` checks a format string against its arguments.
- `@Interpolates` enables [inline holes](interpolates.md).
- `@deprecated` marks a declaration, struct member or parameter that new code should not use. A use of the declaration or the member, or a call that passes the parameter (by name or by position), warns with `deprecated-use`. The note takes no arguments and runs to the next whitespace, so put a space after it on a parameter (`old := true @deprecated )`), a note after a declaration goes after its `;`, and keep a deprecated parameter last, so positional calls never reach it. `-A deprecated-use` allows it.
- `@Cold` marks a procedure that runs only when something has gone wrong, such as a failed assertion. Native builds compile it, and code only it reaches, without optimization to save build time. Behaviour is the same.

## `#must` and `#discard`

`#must` is a jacket extension. It makes discarding a result a compile error. `#discard` on a parameter makes the callee unable to use it and the caller never evaluates the argument.

```jai
only :: () -> int, bool #must { return 1, true; }
only();            // error: the result of `only` is marked #must and cannot be discarded
_, ok := only();   // fine

assert :: (cond: bool, #discard msg := "") { ... }   // msg is type-checked, never evaluated
```

### `#must`

- `#must` on a result makes discarding it a compile error {#note.6} {#must.1}.
- It is per result: `-> int, bool #must` marks the second {#must.5}.
- The check runs when code is generated, not during type checking. A call passed as `Code` to a macro that never runs it doesn't violate `#must` {#must.6}.
- `a := f();` uses only the declared names, so results beyond them may not be `#must` {#must.7}. `_ := f();` counts as use {#must.8}.
- Calls through procedure values and operator overloads don't carry `#must`, because the flag lives on the declaration {#must.9}.

### `#discard`

- `#discard` on a parameter means the callee can't use it {#must.2} and the caller never evaluates the argument {#must.3}. That is how `Basic.assert` costs nothing when assertions are off {#must.4}.
- The argument is still type-checked. `#discard x: $T` infers `T` {#must.10}, and type errors are reported {#must.11}.
- Defaults such as `#discard loc := #caller_location` aren't evaluated either {#must.12}.

## `#target_features`

```jai
sum_avx2 :: (xs: [] u8) -> u64 #target_features "avx2,bmi2" { ... }
```

Native code for the procedure may use the listed CPU features on top of the build's. A leading `-` removes one.

- Names the target doesn't have are dropped. One source can list x64 features and still build for arm64 or wasm.
- The interpreter ignores the directive.
- LLVM inlines a procedure only into callers with at least its features. Calling it from baseline code is a real call, which is what a dispatch table wants ([SIMD](../extensions/simd.md)).
- Vector intrinsics still lower for the build's features, not the procedure's.
- The program's own files get a `target-features-directive` warning. Libraries do not.

## Changing it

- New expression directive: a `Directive` variant in `parser/directive.rs` and an arm in `parse_directive_expr`. New procedure flag: a `ProcFlag` variant and an arm in `apply_proc_flag` (`parser/procedure.rs`), read in `sema/procs.rs`.
- Code that drops call results must call `check_must_used` right after the call. New call forms must route arguments through `precheck_args_deferring`.
- A check that rejects programs needs a negative test in `tests/corpus/negative/` and a manifest entry.
