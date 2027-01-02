# Imports, loads and file scopes

`#import` brings a module into a program, `#load` brings in a source file, and three scopes decide which declarations each file can see.

## Scopes

### Scope kinds

The language has three scopes for declarations: export, module and file. Each declaration belongs to whichever of these is active where the declaration appears. A declaration placed after `#scope_export` is visible to a program that imports the module.[1][2]

### Scope directives

A scope directive governs the code after it until a later scope directive replaces it, and this applies to `#scope_file`, `#scope_module` and `#scope_export` alike. `#scope_module` introduces a module scope, and declarations placed under it are visible throughout the module and only inside that module. `#scope_file` limits the declarations that follow it to the file in which it is written.[3][4][5][6][7]

```jai
#scope_file
open_t_target := 0.0;
```

### Visibility across files

A declaration in a file scope is not visible to other files.[8][9]

## Imports

### Import directive

`#import` followed by a quoted module name imports that module, and the compiler resolves the name by searching the configured module directories. Naming the import with a constant makes the module's members reachable through that name.[10][11][12][13]

```jai
Math :: #import "Math";
```

`#import` and `#load` also accept the string in parentheses: `#import("Math");`, `#load("draw.jai");`.[14]

### Import parameters

A parenthesized list after the module name holds module parameters, and a second parenthesized list holds program parameters. The second list can also hold `MEMORY_DEBUGGER=true`, which enables the memory debugger. An empty first list is written `()`, which imports the module with no module parameters.[15][16][17]

```jai
#import "Basic"()(ENABLE_ASSERT=false);
```

### Named and selective imports

A bare import brings in every name of the module by default, and those names may clash with existing ones.[18]

A named import binds the module to a name, and single members can then be declared from it, as in `trim :: String.trim;`. Combining `using,only` with `#import` imports only the selected declarations from a module.[19][20] A name listed in `using,only` that the module does not have is an error. Two loaded files of a module may each write a named import under one name when both name the same module with the same parameters; repeating it in one file is an error.

```jai
using,only(trim) String :: #import "String";
```

### Import scope

An import introduces its names into the import scope, which lies above the module scope. A declaration in the program, at file, module or local level, takes precedence over an imported name of the same spelling.[21] Where an import appears relative to other code in a file does not change how it works. An import directive performs a fixed operation and ignores scope directives. The only exception is a name bound to the import, which scope directives can affect.[22][23][24]

An import declaration inside a procedure body acts on the module scope, not only on the body's local scope.[25]

### Deduplication

An import is visible to every file of the program or module that makes it, whichever file holds it. Repeated imports with identical parameter lists are deduplicated, except when a module is deliberately instantiated several times. An import with a different parameter list produces a separate module, even when the resulting parameters are equal.[26][27][28][29]

Modules may import each other, directly or through a chain.

### Module lookup

Lookup checks the local `modules` folder first. For a module, that folder is checked for a file named with the module's name followed by `.jai`, or for a directory named with the module's name. A module made of a single source file is imported by its module name. A module made of several files is a directory with the module's name that holds a required `module.jai` file.[30][31][32]

### Module isolation

A module is walled off from the rest of the program: the application scope is out of its view, and so is the main program's global namespace. Names defined outside a module therefore cannot make it fail to compile. An operator overload defined in one module is not visible to another unless it has been exposed to it.[33][34][35]

The files of a module see its `#scope_module` declarations, and a program that imports the module sees only what the module exports. A program configures a module through its module parameters rather than by inserting text into it. A module can be instantiated with differing sets of parameters.[36][37][38]

### Compiler modules

The modules distributed with the compiler are not regarded as a standard library, and programs are not forced to use the copies supplied with it. The `Compiler` module can be imported from Jai source.[39][40][41][42]

### Metaprograms

Import statements can be examined from within a metaprogram. Module source can be examined and changed by a metaprogram, just as the program's own source can.[43][44]

## Module parameters

`#module_parameters` declares module parameters, each with a name and optionally a type and a default value. A module parameter may hold a struct, an enum value, an integer or a type, and may be an enum with named members. A parameter may take a default with `:=`, as `DEBUG_MODE` does here, while `CACHE_LINE_SIZE` is declared as an `s32` with a default of `64`.[45][46][47][48]

```jai
#module_parameters (DEBUG_MODE := false, CACHE_LINE_SIZE: s32 = 64);
```

A parameter whose default is a member of an enum, such as `E := Kind.X`, has that enum's type, and an import gives it what a declaration of that type accepts: a member (`E=.Y`) or a number, while a string or a boolean is a type error. A default the import replaces is not evaluated.

### Scope and evaluation

Module parameter declarations are in their own higher scope, so they never rely on the module's other variables. The module may define its parameter types, and other code can obtain those types before the rest of the module is compiled.[49][50]

Module parameters are evaluated during compilation, so the module can shape its code from their values. The body of a module with parameters is not compiled until values for them are given.[51][52]

Two `#import` directives with the same argument list share one copy of the module, and those with different argument lists are kept apart.[53]

### Program parameters

A `#module_parameters` directive may hold a second, optional parameter list. It designates program parameters, which the main program sets once. Here the first list is empty and the second gives defaults to two parameters.[54][55]

```jai
#module_parameters () (MEMORY_DEBUGGER := false, ENABLE_ASSERT := true);
```

A module can make use of a program parameter that the main program sets, and importing modules never have to know about or expose it. Submodules implicitly use the values of program parameters when they import other modules.[56][15]

## Loading source files

### Load directive

`#load` brings source files into the program, whereas `#import` brings in modules. The position of the directive in the file does not matter. A file is loaded into a module once: when two files of the module both load it, the second `#load` is skipped.[57] Loading it twice from one file is an error. A quoted file path after `#load` brings that source file into the compilation.[58][59][12][60][61]

```jai
#load "buffer.jai";
```

## Namespaces

A namespace is a named scope whose contents have global storage. When a struct instance is brought into a namespace with `using`, its members can be reached by name. Two procedures with identical names and parameters can occupy separate namespaces. Bringing both into a single namespace by import is an error, because calls would be ambiguous.[62][63][64]

A name that two imports declare as different types, constants or modules is ambiguous where it is used, not where it is imported; two names for the same type, constant or module are not. Write `M :: #import "M";` and `M.name` to say which one is meant.

Every enum forms its own namespace. Members of two enums can therefore share a name, and an enum member does not clash with other names.[65][66][67]

## Errors

### Module and file errors

A module that cannot be found in any module search directory is an error. Loading a file that does not exist is an error.[68][69]

[1]: @jblow-stream-2021-04-18-game-gramming-pro-edition 2:49:04
[2]: @steven-mccauley-2026-11-22-learning-jai-programming-episode-5 0:22:48
[3]: @reddit-2024-07-03-what-do-scope-module-scope-file-lbeg441
[4]: @jblow-stream-2025-07-14-compiler-game-programming 2:38:12
[5]: @karl-zylinski-2025-08-12-morning-stream-some-more-jai 0:52:05
[6]: @jblow-stream-2025-03-19-macrodata-refinement 0:51:57
[7]: @steven-mccauley-2026-11-22-learning-jai-programming-episode-5 0:22:20
[8]: @jblow-stream-2023-01-21-trying-push-keys-right-order 0:26:56
[9]: @jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long 3:23:17
[10]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0 0:07:20
[11]: @jblow-stream-2021-07-02-making-thing 1:15:22
[12]: @jblow-stream-modern-c 1:49:54
[13]: @valigo-2026-05-19-world-not-ready-jai 0:05:14
[14]: @ksnnacar/enet-jai examples/example.jai:3
[15]: @jblow-stream-2021-07-02-making-thing 1:00:26
[16]: @jblow-stream-2022-01-01-making-value-people 2:07:33
[17]: @jblow-stream-2022-01-01-making-value-people 1:10:18
[18]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 1:50:58
[19]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 1:51:14
[20]: @jblow-stream-2025-03-19-macrodata-refinement 0:54:10
[21]: @jblow-stream-2024-11-06-compiler-q-september-2024 1:56:45
[22]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:22:05
[23]: @jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice 0:16:19
[24]: @jblow-2023-03-14-compiler-q-march-4-2023 0:16:19
[25]: @karl-zylinski-2025-08-12-morning-stream-some-more-jai 0:41:49
[26]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 1:28:48
[27]: @jblow-stream-2021-07-02-making-thing 0:02:13
[28]: @jblow-stream-2021-07-02-making-thing 0:15:37
[29]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 1:32:12
[30]: @andreherman-2026-11-18-pong-from-scratch-jai-1 0:10:13
[31]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 1:30:32
[32]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 1:30:48
[33]: @jblow-stream-2022-09-11-compiler-ez-claps 2:30:31
[34]: @jblow-clips-2026-11-18-jonathan-blow-why-jai-rejects-object 0:08:47
[35]: @valigo-2025-02-28-bootstrapping-my-jai-opengl-loader 1:05:39
[36]: @jblow-stream-2021-06-24-bugsnax-little-old-place-where 0:58:04
[37]: @jblow-clips-2026-09-10-jonathan-blow-solving-dependency-hell-memory 0:05:31
[38]: @tsoding-daily-2026-05-05-functional-programming-balls 2:21:03
[39]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 1:29:16
[40]: @jblow-2020-12-06-q-programming-language-users 1:02:57
[41]: @jblow-2024-09-16-compiler-q-september-2024 1:23:24
[42]: @jblow-stream-2023-06-09-compilerrrrrr 0:42:32
[43]: @jblow-stream-2019-01-29-christmastream-compiler-programming-2 0:02:42
[44]: @jblow-stream-2019-01-29-late-night-compiler-work 0:14:26
[45]: @jblow-stream-2019-01-29-libraries-discussion 1:48:45
[46]: @jblow-stream-2021-03-29-compiler-thread-stuff 4:27:11
[47]: @jblow-stream-2022-07-18-line-must-be-drawn-here 0:34:01
[48]: @jblow-stream-2025-03-19-overtime-contingency-protocol 1:16:50
[49]: @jblow-stream-2023-11-01-nightpiler 1:25:19
[50]: @jblow-stream-2023-11-01-nightpiler 1:24:47
[51]: @jblow-stream-2019-01-29-libraries-discussion 1:48:32
[52]: @jblow-stream-2019-01-29-libraries-discussion 1:26:13
[53]: @jblow-stream-2021-07-02-making-thing 0:26:08
[54]: @jblow-stream-2021-07-02-making-thing 0:28:04
[55]: @jblow-stream-2021-07-02-making-thing 0:29:16
[56]: @jblow-stream-2021-07-30-harvey-dent-can-we-trust-him 0:47:51
[57]: @uncrumpled2/jai-system-hotkey jai_src/tests/register_test.jai:5
[58]: @jblow-stream-modern-c 5:47:50
[59]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 4:35:04
[60]: @cakez-2023-11-27-i-tried-jai-can-it-replace 0:11:51
[61]: @jblow-2015-09-27-livestream-compressed-audio-usage-sample-program 0:59:33
[62]: @jblow-stream-2019-01-29-compiler-work-using-improvements 2:17:00
[63]: @jblow-2018-06-06-game-engine-programming-settable-starting-level 0:33:34
[64]: @jblow-2018-05-29-wrong-turn-part-1 0:31:00
[65]: @jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info 0:39:31
[66]: @jblow-2014-11-12-namespaces-using-part-1 0:46:49
[67]: @jblow-stream-2020-12-04-programming-lets-try-make-diagonal-lily 1:10:00
[68]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 1:30:05
[69]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one 0:02:03
