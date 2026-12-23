# Parameters and arguments

Parameters, default and named arguments, varargs and how arguments are passed.

## Declaring parameters

Procedures declare parameters, and each call supplies arguments for them. Argument lists accept comma-separated declarations, but a semicolon is not valid inside a parameter declaration. A parameter is declared as a name, a colon, and a type, and a pointer type is written with `*` before the type name. The example below declares a pointer parameter `vp` and a `float` parameter `dt`.[1][2][3][4][5]

```jai
draw_hud :: (vp: *Viewpoint, dt: float) {
```

A `$` before a type name in a parameter's type makes that procedure polymorphic. The declaration below takes `count` as any type `T`.[6]

```jai
count: $T
```

A procedure can take an array as an argument, and an array-view parameter accepts a fixed-size array or a dynamic array, so a single procedure covers both. A procedure can be passed as an argument to another procedure. The example below passes `B` to `A`, which calls the procedure it receives with the value 5.[7][8][9]

```jai
A :: (proc : (int) -> int) -> int {
    return proc(5);
}

B :: (arg : int) -> int {
    return arg + 1;
}

A(B);
```

## Compile-time and type parameters

A parameter whose name is prefixed with `$` is a compile-time parameter, and its argument must be a constant. The compiler produces a version of the procedure for each value it is given, so a `bool` parameter gives one version for `true` and one for `false`, and each can leave out the code that only the other needs.[10][11][12][13]

```jai
sin_or_cos :: (x: float64, $IS_SIN: bool) -> float64
```

Types are first-class values, so a procedure may receive one as an argument. A compile-time parameter such as `$T: Type` receives a type, which is fixed during compilation, and the body can declare variables of that type.[14][15][16]

## Implicit context

Each procedure receives a runtime context as its implicit first parameter, which holds the allocator and the logger. `,,` after a call's arguments changes the context for that call, so a call that substitutes a pool allocator makes its allocations in that pool.[17][18][19][20]

## Struct parameters

A struct can take parameters, and its parameter list has the same shape as a procedure's parameter list. Parameter-list syntax on a struct declares parameters for that struct and does not make the struct a procedure. Parameter values can be of any kind, and one or more parameters may have default values.[21][22][23][24][25]

Struct parameters are settled during compilation, so they are constants and need no `$`. A struct's array length may depend on a parameter. A struct's arguments may not refer to `#this`, because that would be circular. A procedure argument may be a pointer to a struct whose size is not yet known. Overloads of parameterized types are unsupported, and declaring one is an error.[26][27][28][29][30][31][32][33][34]

## Passing arguments

A struct argument is passed by value. A struct or array parameter is read-only inside the procedure, so assigning to it or to one of its members is an error. A scalar parameter such as an `int` can be assigned, which changes only the procedure's copy.[35][36][37][38]

Arguments of up to eight bytes are passed by value. Larger arguments may be passed by reference internally; the language does not treat these as pointers, and the procedure cannot modify the caller's value through them.[39][40][41]

## Argument matching

Arguments can be supplied by name, and the compiler sorts them into parameter order. A call that names an argument with no matching parameter is rejected. A polymorphic call does not convert between integer and float arguments to make types agree.[42][43][44][45]

When a parameter has an enum type, an argument written with a leading dot is taken as a member of that enum. A struct literal such as `.{}` takes its type from the parameter in the same way. The example below passes `.A` to a procedure whose parameter has type `Foo`.[46]

```jai
Foo :: enum
{
A;
B;
}

bar :: (foo : Foo) {}
bar(.A);
```

## Argument errors

A call that leaves out a required argument is an error.[47][48]

## Variable arguments

For a type-safe variadic procedure (`args: ..Any`), the compiler places each argument into an `Any` that the procedure can inspect.[49]

## Module parameters

### Declaration

`#module_parameters` declares module parameters, each with a name and optionally a type and a default value. A module parameter may hold a struct, an enum value, an integer or a type, and may be an enum with named members. A parameter may take a default with `:=`. The example below gives `DEBUG_MODE` a default of `false` and declares `CACHE_LINE_SIZE` as an `s32` with a default of `64`.[50][51][52][53]

```jai
#module_parameters (DEBUG_MODE := false, CACHE_LINE_SIZE: s32 = 64);
```

A parameter whose default is a member of an enum, such as `E := Kind.X`, has that enum's type, and an import gives it what a declaration of that type accepts: a member (`E=.Y`) or a number, while a string or a boolean is a type error. A default the import replaces is not evaluated.

### Scope and evaluation

Module parameter declarations are in their own higher scope, so they never rely on the module's other variables. The module may define its parameter types, and other code can obtain those types before the rest of the module is compiled.[54][55]

Module parameters are evaluated during compilation, so the module can shape its code from their values. The body of a module with parameters is not compiled until values for them are given.[56][57]

### Imports

Two `#import` directives with the same argument list share one copy of the module, and those with different argument lists are kept apart.[58]

## Program parameters

A `#module_parameters` directive may hold a second parameter list, which is optional. The second list designates program parameters, which the main program sets once. The example below leaves the first list empty and gives defaults to two parameters in the second list.[59][60]

```jai
#module_parameters () (MEMORY_DEBUGGER := false, ENABLE_ASSERT := true);
```

A module can make use of a program parameter that the main program sets, and importing modules never have to know about or expose it. Submodules implicitly use the values of program parameters when they import other modules.[61][62]

[1]: @jblow-stream-2021-11-12-compiler-fixprovements 0:22:40
[2]: @jblow-stream-2019-01-29-compiler-livestream-fixing-bugs-small-tasks 0:42:30
[3]: @jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe 0:49:48
[4]: @jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long 0:19:22
[5]: @jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0 0:28:37
[6]: @jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long 7:10:02
[7]: @nuno-afonso-2020-01-10-joy-programming-jai-part-5-functions 0:17:50
[8]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line 1:44:51
[9]: @reddit-2023-07-11-doeswill-jai-have-interfacetrait-types-doeswill-jrjtn90
[10]: @jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math 2:17:01
[11]: @jblow-stream-2020-06-22-game-programming-animation-related-stuff-7 1:19:17
[12]: @jblow-stream-2021-11-01-compilers-can-compile-programs 0:15:01
[13]: @jblow-2018-02-05-super-stream-sunday-more-compiler-debugging 0:54:13
[14]: @valigo-2026-01-27-worst-thing-about-writing-c 0:18:42
[15]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1 2:06:06
[16]: @jblow-stream-2020-06-22-compiler-lets-documenting 2:43:00
[17]: @jblow-2024-09-16-compiler-q-september-2024 0:08:00
[18]: @jblow-2017-01-25-livestream-compiler-refactoring-cleanup 2:19:38
[19]: @tsoding-daily-2026-06-11-stealing-ideas-from-nixos 1:22:16
[20]: @tsoding-daily-2026-06-11-stealing-ideas-from-nixos 1:22:30
[21]: @jblow-2016-03-17-demo-structs-parameters 0:02:50
[22]: @jblow-2020-03-30-discussion-making-programming-language-parsers 0:29:34
[23]: @jblow-stream-2021-03-21-morning-compiler-programming 4:20:16
[24]: @jblow-2017-05-27-q-switch-location 0:16:20
[25]: @episode-7-unions-2026-11-24-learning-jai-programming 0:18:42
[26]: @jblow-2016-03-17-demo-structs-parameters 0:03:26
[27]: @jblow-stream-2021-12-10-documenting-continued 0:38:01
[28]: @jblow-2016-03-17-demo-structs-parameters 0:03:19
[29]: @jblow-stream-2020-06-22-programming-discussion-making-programming 1:10:08
[30]: @jblow-stream-2019-09-04-working-that-compiler-stuff-2 0:31:41
[31]: @jblow-2015-08-05-demo-bounds-check-here-strings-overloading 1:08:05
[32]: @jblow-stream-2019-09-04-learning-design-patterns-webscale-big-data 3:22:40
[33]: @jblow-2018-05-27-compiler-debugging-experimenting-eye-tracker 0:26:32
[34]: @jblow-stream-2022-03-15-delivering-value-people 1:12:54
[35]: @valigo-2025-10-26-native-desktop-programming-immediate-mode-ui 2:05:05
[36]: @valigo-2025-10-26-native-desktop-programming-immediate-mode-ui 2:06:30
[37]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2 3:09:01
[38]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one 0:02:03
[39]: @valigo-2025-10-26-native-desktop-programming-immediate-mode-ui 2:03:12
[40]: @valigo-2025-10-26-native-desktop-programming-immediate-mode-ui 2:04:09
[41]: @valigo-2025-10-26-native-desktop-programming-immediate-mode-ui 2:04:19
[42]: @jblow-2017-06-27-polymorphism-cleanup-5 0:15:58
[43]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 1:33:15
[44]: @valigo-2025-02-03-jai-programming-hunting-bugs-my-gaming 2:33:39
[45]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:06:30
[46]: @reddit-2025-05-16-why-dont-jai-users-share-their-msn1uew
[47]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him 2:19:54
[48]: @jblow-stream-cutting-down-trees 2:30:08
[49]: @jblow-2015-05-06-replacing-printf 0:03:50
[50]: @jblow-stream-2019-01-29-libraries-discussion 1:48:45
[51]: @jblow-stream-2021-03-29-compiler-thread-stuff 4:27:11
[52]: @jblow-stream-2022-07-18-line-must-be-drawn-here 0:34:01
[53]: @jblow-stream-2025-03-19-overtime-contingency-protocol 1:16:50
[54]: @jblow-stream-2023-11-01-nightpiler 1:25:19
[55]: @jblow-stream-2023-11-01-nightpiler 1:24:47
[56]: @jblow-stream-2019-01-29-libraries-discussion 1:48:32
[57]: @jblow-stream-2019-01-29-libraries-discussion 1:26:13
[58]: @jblow-stream-2021-07-02-making-thing 0:26:08
[59]: @jblow-stream-2021-07-02-making-thing 0:28:04
[60]: @jblow-stream-2021-07-02-making-thing 0:29:16
[61]: @jblow-stream-2021-07-30-harvey-dent-can-we-trust-him 0:47:51
[62]: @jblow-stream-2021-07-02-making-thing 1:00:26
