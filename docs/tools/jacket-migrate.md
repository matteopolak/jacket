# jacket migrate

`jacket migrate` rewrites code written for an older Jai so it compiles with the current language. By default it only prints the diff. `--apply` writes it.

```sh
jacket migrate                      # the project: show what would change
jacket migrate src/ --apply         # write the changes under src/
jacket migrate --list               # every migration, one line each
jacket migrate --only renamed-identifiers
```

The project's `jacket.toml` sets which files belong to the project, as for `jacket lint`: a folder stands for the `.jai` files under it that `exclude` and git's ignore rules leave in, and a file you name is always migrated. There is no configuration of its own. The standard library comes from `JAIC_STDLIB`, or from beside the installed tools.

## Migrations

| Name | Old form | New form |
|---|---|---|
| `foreign-library-directive` | `#foreign_library "x"`, `#foreign_system_library "x"` | `#library "x"`, `#system_library "x"` |
| `vector-component-constructor` | `make_vector2(x, y)` (one argument per component), also when an argument starts with `cast` or `xx` | `Vector2.{x, y}`; a qualifier stays (`M.Vector3.{...}`) |
| `renamed-identifiers` | `Swap(*a, *b)`, `get_time()`, `bubble_sort(a, f)`, `__temporary_allocator`, `compiler_get_command_line_arguments()`, `Build_Output_Type.NO_OUTPUT` | `swap(...)`, `seconds_since_init()`, `quick_sort(a, f)`, `temp`, `get_build_options().compile_time_command_line`, `Build_Options.Output_Type.NO_OUTPUT`; only where the old name is unknown or the standard library's deprecated alias |
| `renamed-arguments` | `file_list(p, follow_symlinks = f)`, `NewArray(n, T, initialized = x)` (a deprecation warning) | `file_list(p, follow_directory_symlinks = f)`, `NewArray(n, T, initialize = x)` |
| `removed-modules` | `#import "Render";` | a note: `Dynamic_Font` is in `Simp`; no rewrite |
| `long-double-module` | `#import "Extensions/Long_Double";`, `x: Long_Double;`, `LONG_DOUBLE_IS_WIDE` | the import removed, `x: float128;`, `true` |
| `allocator-context-argument` | `New(T, allocator = a)`, `f(allocator = a)` | `New(T,, allocator = a)`, `f(,, allocator = a)` |
| `versioned-module-import` | `#import "freetype-2.12.1";` | `#import "freetype";`, when a module named `freetype` exists |
| `ifx-semicolon-before-else` | `ifx c a; else b` | `ifx c a else b` |
| `table-find-result-order` | `value, found := table_find(t, k);` | `found, value := table_find(t, k);` |
| `place-directive` | `#place a;` before a struct member | `#overlay(a)` before it |
| `prefix-dereference` | `<<p`, `<<cast(*T) p` | `p.*`, `(cast(*T) p).*` |
| `decoded-marker-free` | `free(*v, Json_Decoded)`, and `Toml_Decoded`, `Csv_Decoded`, `Protobuf_Decoded` | `free_json(*v)`, `free_toml(*v)`, `free_csv(*v)`, `free_protobuf(*v)`; a module qualifier on the callee stays |
| `backtick-return` | `` `return x; `` in a macro | `return,invoker x;` |
| `backtick-defer` | `` `defer s; `` in a macro | `defer,scope(caller) s;` |
| `backtick-push-context` | `` `push_context,defer_pop c; `` in a macro | `push_context,defer_pop(caller) c;` |
| `backtick-name` | `` `name += 1; `` in a macro | `caller.name += 1;` |
| `backtick-for-expansion` | a `for_expansion` with `` `it := x; `it_index := i; `` and `#insert body;` | locals, `#scope_bind(iterators)(it, it_index);` and `#insert,scope(body_scope) body;` |

- `table-find-result-order` rewrites only after the checker reports a `bool` used where the first name's value is wanted (`return value;`, `for value`), or a non-`bool` used as the second name's condition. It then swaps every `a, b := table_find(...)` of that file, since a later declaration shows no error until an earlier one is fixed. A table whose values are `bool` type-checks in either order, so a file with no such error is left alone.
- `ifx-semicolon-before-else` removes the `;` only when an `ifx` with no `else` of its own opens the same expression.
- `place-directive` handles `#place name;` with a plain member name.
- `prefix-dereference` leaves a `<<` after a value (`a << b`) alone, and puts the operand in parentheses unless it is a name followed by members, calls, indexes or `.*`.
- `decoded-marker-free` rewrites a `free` call whose last argument is a decoder marker, with or without a module qualifier on the marker.
- The `backtick-*` migrations add `caller := #scope_caller` as the last parameter of the macro, or reuse one it already has, and pick `caller_scope` (then `caller_scope_2`, ...) when the macro uses the name `caller`. All of them mean the same as the old forms, so every occurrence is rewritten.
- A backtick that declares a name (`` `made := 3; ``) has no replacement and stays, apart from a `for_expansion`'s. A macro that ends in a variadic parameter cannot take the parameter, and a `for_expansion` is called with a fixed parameter list: each gets a note.
- `backtick-for-expansion` needs every backtick-declared name to be declared once, in a block that holds every `#insert` of the body. A name declared in the branches of an `if`, or several names in one statement (`` `a, `b := f(); ``), get a note.

### Caveats

- `bubble_sort` is stable and `quick_sort` is not. Equal elements may change places after the rewrite.
- `seconds_since_init` counts seconds as a `float64` from the program's start. Check code that compares it with another clock.

## How migrations run

Each migration is named after the feature that changed (`foreign-library-directive`), not a language version. Migrations recognise the old form on their own, so you give no "from" version. Every migration runs, and those that find nothing do nothing.

Migrations come in two kinds:

- **Token migrations** rewrite a form that the current language rejects outright, such as a removed directive.
- **Error migrations** answer a compile error that the current compiler reports on the old form. For example, `renamed-identifiers` rewrites a name that is unknown only where the checker reports `unknown-identifier` for it. A program that declares or imports its own procedure of that name has no error there, so it is left alone.

Neither kind can touch code that already means something today. A migration whose old form could also be valid current code with a different meaning is marked ambiguous. It runs only when you name it with `--only`, and `--list` says so.

`jacket migrate` plans all edits in memory:

1. Find the files a migration could change: those with a token migration's old form, and those whose text holds something an error migration answers (`table_find`, `Swap`, an `allocator =` argument). Compile the programs that include them and record the errors. Other files are not compiled, so a run that finds nothing to migrate compiles nothing.
2. Run the migrations and apply the edits that don't overlap.
3. Compile again over the edited text, without writing anything. Only the programs that include an edited file are compiled again.
4. Repeat steps 2 and 3 until nothing changes, for at most 8 passes.
5. Compare the final errors with the original errors, matched by file, code and message.

If a pass adds an error that the original didn't have, the plan tries each migration of that pass alone. A migration that adds an error is wrong for this code. The command leaves its rewrites out, prints its errors, and exits 1. The other migrations are still planned, and `--apply` writes them. Errors that no migration covers are left alone and counted in a note. The count covers the files that were compiled.

Files that are not UTF-8 text are not read or edited. A `note:` lists each one.

When a migration finds the old form but can't tell what it should become, it reports a `note:` with what to do by hand instead of guessing.

## The git guard

Before `--apply` writes anything, it checks that git could give every file back:

- Each file must be in a git work tree. Otherwise it stops. `--allow-no-vcs` skips this check.
- Each file must be tracked and have no staged or unstaged changes, so the migration's edits never mix with yours. Otherwise it lists the files and stops. `--allow-dirty` skips this check.

Each file is written through a temporary file in the same folder, and only if it still holds the text the plan started from.

If the code is in a git repository but `git` isn't installed, the command fails with an install hint. It never skips the check.

## Exit status

| Status | Meaning |
|---|---|
| 0 | Nothing to migrate, a clean dry run, or the files were written |
| 1 | A migration was left out because it would add errors; the others were planned, and written with `--apply` |
| 2 | A usage problem, an unknown migration, or a refusal from the git guard |

## Requirements

`git` is needed for `--apply` inside a repository.

## Changing it

Migrations are written from what changed in jaic. Never name a language version in a migration's name or text.

The planner is `jailint::migrate::plan`. It uses `jailint::driver` to compile roots and collect compile errors, with an in-memory overlay (`driver::Options::overlay`) for the edited text. `similar` prints the diffs.

To add a migration:

1. Write the test first, in `crates/jacket/tests/migrate.rs` or the unit tests in `crates/jailint/src/migrate/tests.rs`: old code in, the expected new code out.
2. Add a `Migration` constant to `crates/jailint/src/migrate/rules.rs`. List it in `MIGRATIONS`, which runs in the order the language changed.
   - Use `Detect::Tokens` for a form the current lexer reads but the language rejects.
   - Use `Detect::Error` to answer a diagnostic code. Copy the code from the compiler's output (`error[unknown-identifier]`).
3. Make the detection decide from the code alone, and mark the migration `ambiguous` if it can't. A rename that is only a table entry goes in the table of `renamed-identifiers` or `renamed-arguments`.
4. When no rewrite can be right, return `Answer::Manual` with what to do instead.
5. Add a line to the table above.
