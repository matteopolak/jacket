# Dead-code elimination

`Build_Options.dead_code_elimination` (or `-no_dce`) decides which declarations jaic type-checks when nothing the program runs uses them. Only checking depends on it. Compiled output never contains unreached code.

| Mode | Checked even when unreferenced |
|---|---|
| `.MODULES_ONLY` (default) | Everything in the program's own files |
| `.NONE` (`-no_dce`) | Everything, modules included |
| `.ALL` | Only struct layouts; the rest only if reached |

```jai
y: int = "a";                  // error even though main never uses y
bad :: () { x: int = "a"; }    // error: bodies in the program's files are checked
main :: () { print("hi\n"); }
```

The same declarations in an imported module go unchecked until something calls them. A module can therefore carry stale or other-platform helpers without breaking the programs that import it.

## What is checked

- The program's own files are the files given to the compiler (or a workspace's `add_build_file` and `add_build_string`) and everything they `#load`.
- A module's files are what `#import`, `#import,file` and `#import,dir` load, plus what those `#load` {#dce.7}.
- Under `.MODULES_ONLY`, in the program's files:
  - Every global (type and initializer) and constant is checked {#dce.1}.
  - Every procedure body is checked, including nested ones, unless it is polymorphic or a macro {#dce.2}.
- A struct constant is checked after its struct is laid out, so it can name the struct's members: `PAD :: size_of(type_of(info))` {#dce.13}.
- What those bodies call is checked like any called code. A module procedure called only by an unreferenced program procedure is checked too {#dce.3}.
- A body that checked code names is checked in every mode. This holds also when only compile-time code names it on a branch that never ran, and when the program has no `main`.
- The exception is a body that waits for a `#placeholder` in a program with `do_output = false`. Only the metaprogram branch that did not run would define it.
- Polymorphic procedures are checked per instance and macros per expansion, so never-used ones are never checked {#dce.4}.
- An inactive `#if` branch declares nothing, so nothing in it is checked {#dce.5}.
- `#run`s inside bodies checked this way run, after the top-level `#run`s {#dce.11}. In modules, a body nothing reaches is never checked and its `#run`s never run {#dce.6}.
- `.NONE` applies the program-file rules to every module {#dce.8}. `.ALL` checks only what the program reaches {#dce.9}.
- In every mode, every non-polymorphic struct and union is laid out. A member of an undefined type, or a default of the wrong type, is an error even in an unused struct {#dce.10}.
- Declarations are visited in creation order, so which error is reported does not depend on hashing.

## What is dropped from the output

Compiled output holds only the functions and globals that the exported entry points, globals and runtime information reach. These are dropped at every optimization level {#dce.12}:

- Code lowered only to check something.
- Procedures and variables that only `#run` code uses.

## Differences from Jai

- Jai also checks module declaration headers, globals and constants under `.MODULES_ONLY` and `.ALL`. jaic checks them only when used, except structs.
- Jai compiles unreferenced procedures into the executable. jaic drops them.
- Bodies checked by this pass come after the last `Message_Typechecked`, so a metaprogram never sees them.

## Changing it

- A new kind of unreferenced declaration: extend `unreferenced_entity_wanted` or `check_unreferenced_proc` in the `check_unreferenced` pass (`sema/driver.rs`). The pass runs after `placeholders_final`, so it must not wait on code a metaprogram adds.
- Which files count as the program's: `checks_unreferenced_in`.
- A new IR instruction that refers to a function, global or foreign symbol must be taught to `drop_unreferenced_code`.
- A new sweep failure after a change here is usually a latent sema bug in never-checked code.
