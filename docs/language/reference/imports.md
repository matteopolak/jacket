# Imports, loads and file scopes

`#import`, `#load`, module lookup and the file, module and export scopes.

## Scopes

A declaration belongs to whichever of the export, module and file scopes is active where the declaration appears. [@jblow-stream-2021-04-18-game-gramming-pro-edition, 2:49:04] Each namespace is a named scope whose storage is global. [@jblow-stream-2019-01-29-compiler-work-using-improvements, 2:17:00]

## Import syntax

A module name given as a string after `#import` imports that module. [@jblow-stream-2019-10-01-modern-c, 1:49:54]

```jai
#import "File";
```

A module brought in with `#import` carries the type `Type`. [@reddit-2022-08-19-some-new-questions-about-jai-ikxsnux]

```jai
Math :: #import "Math";
```

Assigning an import to a name binds the module to that name, so its members can be reached through it, and individual names can then be rebound by hand. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 1:51:14] [@valigo-2026-05-19-world-not-ready-jai, 0:05:14]

```jai
Trees :: #import,file "trees.jai";
```

Using `using,only` with `#import` brings a single chosen declaration in from the module. [@jblow-stream-2025-03-19-macrodata-refinement, 0:54:10]

```jai
using,only(trim) String :: #import "String";
```

## Parameter lists

Following the module name with an empty parameter list imports that module. [@jblow-stream-2022-01-01-making-value-people, 2:07:33]

```jai
#import "Basic"();
```

A second parenthesized list after the module's parameter list sets program parameters. [@jblow-stream-2021-07-02-making-thing, 1:00:26] With `MEMORY_DEBUGGER=true` in that list, importing `Basic` turns the memory debugger on. [@jblow-stream-2022-01-01-making-value-people, 1:10:18]

```jai
#import "Basic"()(MEMORY_DEBUGGER=true);
```

## Module forms

A module may be a single source file, which is imported by its module name. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:30:32] A module made of several files is a folder named after the module, and that folder must hold a `module.jai` file. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:30:48]

At compile time, a module takes parameter lists of any types, and each distinct parameter list produces its own module. [@tsoding-daily-2026-05-05-functional-programming-balls, 2:21:03] [@jblow-stream-2021-07-02-making-thing, 0:02:13]

## Module isolation

A module does not share the global namespace of the main program, so names defined elsewhere cannot make it fail to compile. [@jblow-clips-2026-11-18-jonathan-blow-why-jai-rejects-object, 0:08:47] A module imported with `#import` has no view of the application scope. [@jblow-stream-2022-09-11-compiler-ez-claps, 2:30:31] Modules are isolated: an operator overload defined in one module is hidden from other modules until it is made visible there. [@valigo-2025-02-28-bootstrapping-my-jai-opengl-loader, 1:05:39]

No procedure may define more than one local module. [@tsoding-daily-2022-01-25-why-include-files-only-once, 0:47:48] At present, a module cannot contain declarations that execute inside the metaprogram. [@jblow-2024-09-16-compiler-q-september-2024, 0:46:55] Module source is open to metaprogram inspection and modification to the same degree as the program's own source. [@jblow-stream-2019-01-29-late-night-compiler-work, 0:14:26]

## Module lookup

An imported module is resolved by consulting the configured module directories. [@jblow-stream-2021-07-02-making-thing, 1:15:22]

Resolving `import Raylib` checks the local `modules` folder first, for either `Raylib.jai` or a `Raylib` directory. [@andreherman-2026-11-18-pong-from-scratch-jai-1, 0:10:13]

```jai
import Raylib;
```

## Shipped and user-written modules

Compiler modules may be written and distributed by users. [@jblow-stream-2024-11-06-compiler-q-september-2024, 1:51:18] Modules that ship with the compiler are not a standard library. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 1:29:16] The compiler does not require that the Basic module shipped with it be used. [@jblow-2020-12-06-q-programming-language-users, 1:02:57] Jai code can import the `compiler` module. [@jblow-stream-2023-06-09-compilerrrrrr, 0:42:32] When the host OS and the target OS differ, the compile-time `File` module may contain code that differs from the runtime `File` module. [@jblow-clips-2026-10-23-jonathan-blow-what-jai-needs-before, 0:05:38]

## Import deduplication

A repeated import with an identical parameter list is deduplicated, and an import whose parameter list differs is kept separate, even when the resulting parameters match. [@jblow-2024-09-16-compiler-q-september-2024, 1:28:45] [@jblow-stream-2021-07-02-making-thing, 0:02:13] [@jblow-stream-2021-07-02-making-thing, 0:15:37]

Deduplication does not apply to a module with an `add context` that is imported more than once. [@jblow-stream-2021-07-02-making-thing, 0:41:32]

## Import visibility

Importing a module makes it visible across the whole program, whichever file performs the import. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 1:28:48] Names brought in by an import are placed in the import scope, which sits above the module scope. [@jblow-stream-2024-11-06-compiler-q-september-2024, 1:56:45] An import shadows names lower in the scope tree, including file-scope and local variables. [@jblow-stream-2024-11-06-compiler-q-september-2024, 1:58:41] For an import, file scope and module scope are treated alike. [@jblow-stream-2023-06-28-programming-language-user-q, 1:10:17]

An import may appear inside a procedure, where it takes effect in the program's module scope rather than in the procedure's local scope. [@karl-zylinski-2025-08-12-morning-stream-some-more-jai, 0:41:49] [@jblow-stream-2023-06-28-programming-language-user-q, 1:09:51]

An import without a name binds every name of the module, which can produce conflicting names. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 1:50:58] Naming an import `.` brings all of the imported module's names into the current namespace. [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 2:10:44] Imported names may be written qualified or unqualified, and an import does not require an alias. [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 2:08:33] [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 3:36:08] The location of an import relative to other code in the file makes no difference to its effect. [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:22:05]

Importing a module can make its module-scope declarations visible although they are unexported. [@jblow-stream-2021-06-24-bugsnax-little-old-place-where, 0:58:04] Import directives are currently not accepted inside structs. [@jblow-stream-2019-09-04-compiler-big-structural-changes, 0:15:16]

While an import is incomplete, the compiler cannot choose between procedures that share a name, since more of them may still be imported. [@jblow-stream-2019-09-04-working-that-compiler-stuff, 1:00:58]

## Load

The `#load` directive takes a file path and loads the Jai source file it names. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 4:35:04]

```jai
#load "buffer.jai";
```

Items brought in by a load go into file scopes that sit below the application scope. [@karl-zylinski-2025-08-12-morning-stream-some-more-jai, 0:48:11]

A caller can use a procedure defined in a file brought in by `#load`, and removing that `#load` leaves the caller unable to see the procedure. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:07:42]

```jai
#load "pool.jai";
```

The compiler prevents a file from being loaded a second time. [@jblow-2015-09-27-livestream-compressed-audio-usage-sample-program, 0:59:33] A name-mapping expression used with `#load` or `#import` must be a procedure taking exactly one argument and returning exactly one value. [@jblow-2018-05-27-serious-lambda-refactor-part-2, 0:15:45] Loading applies to a whole program, and importing applies to modules. [@jblow-stream-2019-10-01-modern-c, 5:47:50]

## Scope directives

Definitions after `scope export` are made visible in the application scope. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:22:48] A declaration made under `scope file` is seen only from its own source file. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:22:20] Definitions made under `scope module` can be seen only within their module. [@karl-zylinski-2025-08-12-morning-stream-some-more-jai, 0:52:05] The directive `#scope_export` lets other files see a declaration made in file scope. [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 3:23:17]

The `#scope_file` directive opens a file-scoped block that confines declarations to the file in which it appears. [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 6:21:19] [@jblow-stream-2025-03-19-macrodata-refinement, 0:51:57]

```jai
#scope_file
open_t_target := 0.0;
```

`#scope_module` introduces a module scope, which can hold a `#placeholder` and a `#code` declaration. [@jblow-stream-2025-07-14-compiler-game-programming, 2:38:12]

```jai
#scope_module
#placeholder PLUGIN_INIT_STRING;
MY_MODULE_SCOPE :: #code {};
```

Scope directives leave an import directive unchanged, unless the import has a name attached. [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 0:16:19]

## Circular imports

The compiler tracks no dependencies per module, so it does not report cycles among imported modules. [@x-2021-06-24-1408159418072453120] Some circular imports are not handled, including longer chains of them. [@jblow-stream-2020-12-04-programming-getting-compiler-ready-next, 1:45:21] For a circular import, the compiler may report an undeclared identifier rather than the cycle. [@jblow-stream-2020-12-04-programming-getting-compiler-ready-next, 1:53:06]

## Errors

If a module cannot be located, the compiler's error says that none of the search directories contained it. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:30:05]

A hook runs when an import fails and can replace the import string. [@valigo-2025-11-10-opengl-bindings-from-scratch-jai, 1:16:02]

A name is unavailable until the module that declares it has been imported, and using it earlier is reported as undeclared. [@valigo-2025-02-28-bootstrapping-my-jai-opengl-loader, 3:36:19]

Same-named procedures with matching parameters can exist in separate namespaces, but putting both into one namespace is an error, since calls to them would be ambiguous. [@jblow-2018-05-29-wrong-turn-part-1, 0:31:00]

If an identifier is reported as undeclared because a file-scope declaration it needs is hidden from it, the compiler proposes `#scope_export` for that declaration. [@jblow-stream-2020-12-04-compiler-attacc-bacc-end-3, 4:09:11]

The compiler rejects a `#load` directive added once it has determined that the build has begun. [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 0:12:15]

A `#load` of a nonexistent file produces an error that includes the file location. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:02:03]
