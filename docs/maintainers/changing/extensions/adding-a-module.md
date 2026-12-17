# Adding an extension module

How to add a module to [`stdlib/Extensions/`](../../../extensions/README.md).

- **New module.** Add `stdlib/Extensions/<Name>/module.jai`, a row in the table above, and a page here if the module needs design notes. Nothing in the compiler lists modules. Tests enumerate modules as `Extensions/<Name>` in `tests/compiler/stdlib-targets.txt`.
- **Compiler-backed type.** Add a name to `jaic_type` in `sema/expr/idents.rs`. Programs name it with `#jaic_type name`, as with C's `long double` (`#jaic_type long_double`).
- **Names.** Do not reuse a name that `stdlib/` declares. Those names belong in `stdlib/`.
- **Module lookup.** `#import "Extensions/Uuid"` is a module name containing a `/`. It is joined onto each search directory (`find_module_in` in `crates/jaic/src/sema/modules.rs`). `Extensions/` itself is not searched, so `#import "Uuid";` fails with a help line that names the right import.
- **Editor help.** An unknown identifier that an extension declares gets the import as a quick fix, and `#import "` completion lists the folder.
- **Conventions.** Keep helpers below `#scope_module`. Record public renames in the `Breaking changes` table of `CHANGELOG.md`.
