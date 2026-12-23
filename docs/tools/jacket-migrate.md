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
| `renamed-identifiers` | `Swap(*a, *b)`, `get_time()`, `__temporary_allocator`, `compiler_get_command_line_arguments()`, `Build_Output_Type.NO_OUTPUT` | `swap(...)`, `seconds_since_init()`, `temp`, `get_build_options().compile_time_command_line`, `Build_Options.Output_Type.NO_OUTPUT`; only where the old name is unknown or the standard library's deprecated alias |
| `renamed-arguments` | `file_list(p, follow_symlinks = f)`, `NewArray(n, T, initialized = x)` (a deprecation warning) | `file_list(p, follow_directory_symlinks = f)`, `NewArray(n, T, initialize = x)` |
| `moved-modules` | an `#import` of a [module that moved](#moved-modules), and the declarations it renamed | the new module and names |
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

## Moved modules

The import keeps its form (named, `using`, inside `#if`, an alias), and only the module's name changes. A module of the same name in the project's `modules` folder or import path is the project's own and is left alone.

| Old module | New module | Renamed declarations |
|---|---|---|
| `Extensions/SDL3` | `Extensions/Bindings/SDL3` | |
| `Extensions/Raylib` | `Extensions/Bindings/Raylib` | |
| `Extensions/Environment` | `Extensions/System` | |
| `Extensions/Utf8` | `Extensions/Text` | |
| `Extensions/Byte_Search` | `Extensions/Text` | |
| `Extensions/Pty` | `Extensions/Terminal` | `Session` is `Child`, and `open_session`, `read_session`, `write_session`, `resize_session` and `close_session` end in `_child` |
| `Extensions/Audio_Stream` | `Extensions/Audio` | |
| `Extensions/Simple_Package` | `Extensions/Assets` | |
| `Extensions/Build_Settings` | `Extensions/Build_Profile` | |
| `Extensions/Unicode_Text` | `Extensions/Unicode` | `Unicode_Text_Error`, `_Error_Kind` and `_Options` lose `Text_` |
| `Extensions/Frame_Arena` | `Extensions/Allocators` | `fini` is `free` |
| `Extensions/Stack_Allocator` | `Extensions/Allocators` | `fini` and `release` are `free` |
| `Extensions/Tlsf` | `Extensions/Allocators` | `fini` and `release` are `free` |
| `Extensions/Mimalloc` | `Extensions/Allocators` | `release_heap` is `free` |
| `Crc` | `Extensions/Digest` | `crc64(s)` is `checksum(.CRC64, s)` |

SDL3 and raylib are [libraries jacket builds](dependencies.md#libraries-jacket-builds). A release ships them built; a source checkout builds them with `jacket dep sync`, and `migrate` says so. Neither needs a `jacket.toml` entry.

A renamed declaration is rewritten where it can only be the module's: after the import's alias (`A.fini`), or bare when the import is unnamed and the program declares no `fini` of its own.

### Caveats

- `seconds_since_init` counts seconds as a `float64` from the program's start. Check code that compares it with another clock.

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
