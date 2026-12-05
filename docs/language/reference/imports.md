# Imports, loads and file scopes

`#import`, `#load`, module lookup and the file, module and export scopes.

## Scopes

A namespace is a named scope that holds global storage and is reached through its name. Declarations belong to one of three scopes: export, module, or file. Each declaration is placed in whichever of these scopes is active where the declaration appears. [@jblow-stream-2019-01-29-compiler-work-using-improvements, 2:17:00] [@jblow-stream-2021-04-18-game-gramming-pro-edition, 2:49:04]

### Scope directives

Declarations placed under `scope file` can be seen only from inside their own source file. The hash spelling `#scope_file` restricts declarations within the file that contains the directive in the same way. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:22:20] [@jblow-stream-2025-03-19-macrodata-refinement, 0:51:57]

Declarations placed under `scope module` can be referenced only from inside that module. The hash form `#scope_module` starts a module scope in which a `#placeholder` and a `#code` declaration may appear. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:23:30] [@jblow-stream-2025-07-14-compiler-game-programming, 2:38:12]

```jai
#scope_module
#placeholder PLUGIN_INIT_STRING;
MY_MODULE_SCOPE :: #code {};
```

Declarations placed after `scope export` are put in the application scope. Without it, a declaration stays hidden from other files. The spelling `#scope_export` lets other files see a declaration that was scoped to its own file. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:22:48] [@jblow-stream-2023-01-21-trying-push-keys-right-order-z1nmylmbbw8, 0:26:56] [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 3:23:17]

Each scope directive governs the code that follows it, until another scope directive takes over. Scope directives do not change an import, though a name bound to the import is affected by them. If an identifier is undeclared while a matching file-scope declaration exists that is hidden from it, the compiler suggests `#scope_export` for that declaration. [@reddit-2024-07-03-what-do-scope-module-scope-file-lbeg441] [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 0:16:19] [@jblow-stream-2020-12-04-compiler-attacc-bacc-end-3, 4:09:11]

## Imports

### Import forms

A quoted module name placed after `#import` names the module that the source file brings in. The value that `#import` produces has the type `Type`. Assigning that value to a constant name namespaces access to the module's members through the constant. [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0, 0:07:20] [@jblow-stream-2025-03-05-finishing-reading-this-long-article-then, 0:50:09] [@reddit-2022-08-19-some-new-questions-about-jai-ikxsnux] [@valigo-2026-05-19-world-not-ready-jai, 0:05:14]

```jai
Math :: #import "Math";
```

Giving an import a name binds the module to that name, and selected names can then be rebound by hand. The `using,only` qualifier can be combined with an import to bring in a single selected declaration. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 1:51:14] [@jblow-stream-2025-03-19-macrodata-refinement, 0:54:10]

```jai
using,only(trim) String :: #import "String";
```

Naming an import `.` places every name of the module into the current namespace. An import with no name brings all of the module's names in automatically, and these can collide with names already present. Whether names from an import are written qualified or unqualified is up to the programmer, and an import does not need an alias. [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 2:10:44] [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 1:50:58] [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 2:08:33] [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 3:36:08]

The position of an import within a file does not change its effect. An import may appear inside a procedure, where it acts on the program's module scope rather than only on the procedure's locals. An import may be local, and a procedure can hold no more than one local module. For imports, the difference between file scope and module scope is ignored. [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:22:05] [@karl-zylinski-2025-08-12-morning-stream-some-more-jai, 0:41:49] [@jblow-stream-2023-06-28-programming-language-user-q, 1:09:51] [@jblow-stream-2023-06-28-programming-language-user-q, 1:10:17] [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 3:59:20] [@tsoding-daily-2022-01-25-why-include-files-only-once, 0:47:48]

### Import parameters

`#import "Basic"()` imports the `Basic` module with an empty parameter list. A second parenthesised list placed after the first sets program parameters. [@jblow-stream-2022-01-01-making-value-people, 2:07:33] [@jblow-stream-2021-07-02-making-thing, 1:00:26]

```jai
#import "Basic"()(ENABLE_ASSERT-false);
```

### Import scope and deduplication

The names of an imported module are visible across the whole program once it is brought in, regardless of file. Names an import introduces are stored in the import scope, which sits above the module scope. Within a scope, an import hides names that lie lower in the scope tree, such as file-level variables and procedure locals. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 1:28:48] [@jblow-2024-09-16-compiler-q-september-2024, 1:28:45] [@jblow-2016-03-04-demo-code-modification, 0:25:21] [@jblow-stream-2024-11-06-compiler-q-september-2024, 1:56:45] [@jblow-stream-2024-11-06-compiler-q-september-2024, 1:58:41]

A repeated import with an identical parameter list is deduplicated, while a different list produces a separate module. An import whose list differs stays separate even when the parameters it yields match. A repeated import of a module that has an `add context` is not deduplicated. [@jblow-stream-2021-07-02-making-thing, 0:02:13] [@jblow-stream-2021-07-02-making-thing, 0:15:37] [@jblow-stream-2021-07-02-making-thing, 0:41:32]

### Module lookup

An import is resolved by looking through the directories that are set up as module search locations. When `import Raylib` is resolved, the compiler checks the local `modules` folder first, and it accepts either a `Raylib.jai` file or a directory named `Raylib` there. The keyword `import` is a directive. [@jblow-stream-2021-07-02-making-thing, 1:15:22] [@andreherman-2026-11-18-pong-from-scratch-jai-1, 0:10:13] [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:40:24]

A module made of one Jai source file is imported by its module name. A module that spans several files is a folder bearing the module's name, and that folder must hold a `module.jai` file. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:30:32] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:30:48]

## Modules

The global namespace of the main program is not shared with a module. Modules brought in through `#import` are separate from the application scope and have no view of it, so names outside the module cannot make it fail to compile. Each module is walled off from the others: an operator overload defined in one is hidden from the rest until it is exposed to them. [@jblow-clips-2026-11-18-jonathan-blow-why-jai-rejects-object, 0:08:47] [@jblow-stream-2022-09-11-compiler-ez-claps, 2:30:31] [@valigo-2025-02-28-bootstrapping-my-jai-opengl-loader, 1:05:39]

Through an import, declarations inside a module's own module scope can become visible to the importer, including ones that carry no export marking. A module can be instantiated at compile time several times with parameter sets of any types. [@jblow-stream-2021-06-24-bugsnax-little-old-place-where, 0:58:04] [@tsoding-daily-2026-05-05-functional-programming-balls, 2:21:03]

A module is compiled separately, and the program supplies configuration data to it through a defined interface, not by textually including the module's interface. A metaprogram can examine a program's import statements. Module source is open to metaprogram inspection and modification in the same manner as the program's source. Modules cannot declare code that executes inside the metaprogram. [@jblow-clips-2026-09-10-jonathan-blow-solving-dependency-hell-memory, 0:05:31] [@jblow-stream-2019-01-29-christmastream-compiler-programming-2, 0:02:42] [@jblow-stream-2019-01-29-late-night-compiler-work, 0:14:26] [@jblow-2024-09-16-compiler-q-september-2024, 0:46:55]

The `compiler` module can be imported from Jai code. The modules bundled with the compiler do not count as a standard library, and the compiler does not require programs to use the bundled Basic version. Compiler modules can be written by users and shared with others. [@jblow-stream-2023-06-09-compilerrrrrr, 0:42:32] [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 1:29:16] [@jblow-2020-12-06-q-programming-language-users, 1:02:57] [@jblow-stream-2024-11-06-compiler-q-september-2024, 1:51:18]

## Load directive

The `#load` directive serves programs as a whole, whereas `#import` serves modules. It brings another Jai source file into the program by its path, and the position of the directive in the source does not matter. [@jblow-stream-modern-c, 5:47:50] [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 4:35:04] [@cakez-2023-11-27-i-tried-jai-can-it-replace, 0:11:51]

```jai
#load "buffer.jai";
```

Declarations from a regular load land in a scope directly beneath the application scope, while a module load places them beneath the module scope. Each load directive has an enclosing scope, where it stands, and a target scope that receives its declarations. [@karl-zylinski-2025-08-12-morning-stream-some-more-jai, 0:48:11] [@jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i, 0:54:13] [@jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i, 0:26:45]

A program can be divided into several files grouped by purpose through loads. The compiler does not load the same file twice. A procedure defined in a file brought in by `#load` can be called from another file. Removing that load leaves callers unable to find the procedure. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:34:50] [@jblow-2015-09-27-livestream-compressed-audio-usage-sample-program, 0:59:33] [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:07:42]

A name-mapping expression given to `#load` or `#import` must be a procedure. That procedure takes exactly one argument and returns exactly one value, so procedures of any other arity do not qualify. [@jblow-2018-05-27-serious-lambda-refactor-part-2, 0:15:45]

## Errors

A `#load` directive added once the build has started is rejected by the compiler. A `#load` naming a file that does not exist produces an error message that includes the file location. The compiler does not accept an import directive inside a struct. [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 0:12:15] [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:02:03] [@jblow-stream-2019-09-04-compiler-big-structural-changes, 0:15:16]

When a module cannot be located, the compiler reports that no module search directory contains it. A failed import can be handled through a hook that rewrites the import string. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:30:05] [@valigo-2025-11-10-opengl-bindings-from-scratch-jai, 1:16:02]

Certain circular imports are not handled by the compiler, and longer loops are among them. A cycle may appear as undeclared identifiers instead of as a circular-import report. Modules do not record dependencies, so cycles among imported modules go undetected. While an import is incomplete, name resolution cannot choose between procedures that share a name, since more procedures could yet be imported. [@jblow-stream-2020-12-04-programming-getting-compiler-ready-next, 1:45:21] [@jblow-stream-2020-12-04-programming-getting-compiler-ready-next, 1:53:06] [@x-2021-06-24-1408159418072453120] [@jblow-stream-2019-09-04-working-that-compiler-stuff, 1:00:58]

Two procedures with an identical name and an identical parameter list may coexist in different namespaces. Importing both into one namespace is an error, since calls to that name would be ambiguous. [@jblow-2018-05-29-wrong-turn-part-1, 0:31:00]
