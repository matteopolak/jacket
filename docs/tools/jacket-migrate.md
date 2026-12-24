# jacket migrate

`jacket migrate` rewrites code written for an older Jai so that it compiles with the current language. It only shows you the diff unless you pass `--apply`.

```sh
jacket migrate                      # the project: show what would change
jacket migrate src/ --apply         # write the changes under src/
jacket migrate --list               # every migration, one line each
jacket migrate --only renamed-identifiers
```

For a file with a `<<p` in it, the dry run looks like this:

```text
> migrate  dry run
--- a/main.jai
+++ b/main.jai
@@ -1,5 +1,5 @@
 main :: () {
     p := New(int);
-    x := <<p;
+    x := p.*;
 }
 #import "Basic";
  main.jai:3:10: prefix-dereference
  next       run with --apply to write them
+ 1 rewrite(s) in 1 file(s); nothing written
```

Which files belong to the project comes from `jacket.toml`, as for `jacket lint`: a folder means the `.jai` files under it that `exclude` and git's ignore rules leave in, and a file you name is always migrated. There's nothing else to configure. The standard library comes from `JAIC_STDLIB` or from beside the tools.

## Migrations

| Name | Old form | New form |
|---|---|---|
| `foreign-library-directive` | `#foreign_library "x"`, `#foreign_system_library "x"` | `#library "x"`, `#system_library "x"` |
| `vector-component-constructor` | `make_vector2(x, y)` (one argument per component), also when an argument starts with `cast` or `xx` | `Vector2.{x, y}`; a qualifier stays (`M.Vector3.{...}`) |
| `renamed-identifiers` | `Swap(*a, *b)`, `get_time()`, `__temporary_allocator`, `compiler_get_command_line_arguments()`, `Build_Output_Type.NO_OUTPUT` | `swap(...)`, `seconds_since_init()`, `temp`, `get_build_options().compile_time_command_line`, `Build_Options.Output_Type.NO_OUTPUT`; only where the old name is unknown or the standard library's deprecated alias |
| `renamed-arguments` | `file_list(p, follow_symlinks = f)`, `NewArray(n, T, initialized = x)` (a deprecation warning) | `file_list(p, follow_directory_symlinks = f)`, `NewArray(n, T, initialize = x)` |
| `moved-modules` | an `#import` of a [module that moved](#moved-modules), and the declarations it renamed or moved | the new module and names |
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

Some rewrite only when they can be sure. `table-find-result-order` acts after the type checker reports a `bool` used where the first name's value was wanted, or something else used as a condition where the second name was, and then swaps every `a, b := table_find(...)` in that file, since a later one shows no error until an earlier one is fixed. A table of `bool` values type-checks either way round, so a file with no such error is left alone. `ifx-semicolon-before-else` removes the `;` only when an `ifx` without an `else` of its own opens the same expression, `place-directive` handles a plain member name, `prefix-dereference` leaves `a << b` alone and adds parentheses unless the operand is a name followed by members, calls, indexes or `.*`, and `decoded-marker-free` acts on a `free` whose last argument is a decoder marker.

The `backtick-*` migrations add `caller := #scope_caller` as the macro's last parameter, or use one it already has, calling it `caller_scope` (then `caller_scope_2` and so on) if the macro already uses `caller`. They mean exactly what the old forms did, so every occurrence is rewritten. A backtick that declares a name (`` `made := 3; ``), outside a `for_expansion`, has no new form and stays as it is, without a note. What else can't be expressed stays and gets one: a macro ending in a variadic parameter, which can't take another; a `for_expansion`, whose parameter list is fixed; and in `backtick-for-expansion`, a name declared in the branches of an `if` or several names in one statement, since each declared name has to be declared once, in a block that holds every `#insert` of the body.

One rewrite is worth checking by eye: `seconds_since_init` counts seconds as a `float64` from the start of the program, so look at any code that compared the old value with another clock.

## Moved modules

An import keeps its form (named, `using`, inside `#if` or an alias), only the module's name changing, and a module of that name in the project's own `modules` folder or import path is left alone.

| Old module | New module | Renamed declarations |
|---|---|---|
| `Extensions/SDL3` | `Extensions/Bindings/SDL3` | |
| `Extensions/Raylib` | `Extensions/Bindings/Raylib` | |
| `Extensions/Environment` | `Extensions/System` | |
| `Extensions/Utf8` | `Extensions/Text` | |
| `Extensions/Byte_Search` | `Extensions/Text` | |
| `Extensions/Pty` | `Extensions/Terminal` | `Session` is `Child`, and `open_session`, `read_session`, `write_session`, `resize_session` and `close_session` end in `_child` |
| `Extensions/Audio_Stream` | `Extensions/Audio` | |
| `Extensions/Simple_Package` | `Extensions/Archive` | |
| `Extensions/Build_Settings` | `Extensions/Build_Profile` | |
| `Extensions/Unicode_Text` | `Extensions/Unicode` | `Unicode_Text_Error`, `_Error_Kind` and `_Options` lose `Text_` |
| `Extensions/Frame_Arena` | `Extensions/Allocators` | `fini` is `free` |
| `Extensions/Stack_Allocator` | `Extensions/Allocators` | `fini` and `release` are `free` |
| `Extensions/Tlsf` | `Extensions/Allocators` | `fini` and `release` are `free` |
| `Extensions/Mimalloc` | `Extensions/Allocators` | `release_heap` is `free` |
| `Crc` | `Extensions/Digest` | `crc64(s)` is `checksum(.CRC64, s)` |

`free_package` moved from `Extensions/Assets`, which stays, to `Extensions/Archive`: a program that uses it gets `#import "Extensions/Archive";` beside the Assets import, and `A.free_package` loses the alias.

SDL3 and raylib are [libraries jacket builds](dependencies.md#libraries-jacket-builds), which a release ships built and a source checkout builds with `jacket dep sync`, as `migrate` will tell you, and neither needs a `jacket.toml` entry. A renamed declaration is rewritten only where it can only be the module's: after the import's alias (`A.fini`), or bare when the import is unnamed and the program declares no `fini` of its own.

## The git guard

Before `--apply` writes anything it makes sure git could give every file back. Each file has to be in a work tree, its own when a `#load` reaches another repository or a submodule (`--allow-no-vcs` skips this) and tracked with no staged or unstaged changes, so the migration's edits never mix with yours (`--allow-dirty` skips this). Otherwise it lists the offending files and stops, and if the code is in a repository but `git` isn't installed, it fails rather than skip the check. Each file is written through a temporary file beside it, and only if it still holds the text the plan was made from.

## Exit status

| Status | Meaning |
|---|---|
| 0 | nothing to migrate, a clean dry run, or the files were written |
| 1 | a migration was left out because it would add errors; the others were planned, and written with `--apply` |
| 2 | a usage problem, an unknown migration or a refusal from the git guard |
