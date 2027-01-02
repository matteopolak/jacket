# Parameters and arguments

A procedure declares parameters, and each call supplies arguments for them by position, by name or from their defaults.

## Declaring parameters

Argument lists accept comma-separated declarations, but a semicolon is not valid inside a parameter declaration. A parameter is declared as a name, a colon and a type, and a pointer type is written with `*` before the type name.[1][2][3][4][5]

```jai
draw_hud :: (vp: *Viewpoint, dt: float) {
```

A `$` before a type name in a parameter's type makes the procedure polymorphic. Here `count` is of any type `T`.[6]

```jai
count: $T
```

A procedure can take an array as an argument, and an array-view parameter accepts a fixed-size array or a dynamic array, so a single procedure covers both. A procedure can be passed as an argument too, as `B` is passed to `A` here, which calls it with the value 5.[7][8][9]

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

## Default values

A parameter may carry a default, written after `=` following the parameter's type, and a pointer parameter may default to `null`. A default is an ordinary expression that is evaluated at each call that omits the argument, so it may read a variable or `context`, as in `allocator := context.allocator`.[21][22][23][24][25]

```jai
start_dumping_level_previews :: (only_newer: bool, level_names: *[..]string = null) {
```

A parameter written `name := value` takes its type from the default, and may follow parameters that have types.[26]

```jai
divert_incoming_flows :: (manager: *Entity_Manager, pos: Vector3, diverter: *Entity, restart := false)
```

The defaults of a procedure are attached to that procedure, and a procedure type does not hold them. The language has no syntax for an optional argument that falls back to its type's default.[27][28]

A parameter with a default is optional. A value given by the call is the one used; for an omitted argument, the compiler passes the parameter's own default, and the caller supplies every other argument.[29][30][31][32][33][34]

A parameter can take `#caller_location` as its default value, so that an omitted argument supplies the location of the caller, which is the place in the source where the caller's code lies.[35][36]

```jai
loc := #caller_location
```

## Named arguments

A call can pass a named argument, written with `=`, and the arguments of one call may be given in an order that differs from the order of the parameters. Named arguments may appear after varargs arguments, and a positional argument after a named one fills the parameter that follows the named one. Argument mapping is determined per overload of the called procedure.[37][38][39][40][41][42][43][44][45][46]

Supplying one parameter both by position and by name is an error, and so is a named argument whose name matches no parameter of the called procedure.[47][48][43][44][45][46]

## Argument matching

The compiler sorts named arguments into parameter order. A polymorphic call does not convert between integer and float arguments to make types agree.[43][44][45][46]

When a parameter has an enum type, an argument written with a leading dot is taken as a member of that enum, and a struct literal such as `.{}` takes its type from the parameter in the same way.[49]

```jai
Foo :: enum
{
A;
B;
}

bar :: (foo : Foo) {}
bar(.A);
```

## Passing arguments

A struct argument is passed by value. A struct or array parameter is read-only inside the procedure, so assigning to it or to one of its members is an error, whereas a scalar parameter such as an `int` can be assigned, which changes only the procedure's copy.[50][51][52][53]

Arguments of up to eight bytes are passed by value. Larger arguments may be passed by reference internally; the language does not treat these as pointers, and the procedure cannot modify the caller's value through them.[54][55][56]

## Variadic parameters

A procedure can declare variadic arguments with `args:.. Any`, where `..` precedes the type.[57][58]

```jai
command_output :: (format: string, args:.. Any)
```

The arguments passed for a variadic parameter are collected into an array on the stack, whose count is known at compile time. When there are none, or the element type has size zero, the array is empty and its data pointer is null.[59][60][61][62] For a type-safe variadic procedure (`args: ..Any`), the compiler places each argument into an `Any` that the procedure can inspect.[63]

When a call to a variadic procedure is type checked, the compiler sorts the arguments into their positions and determines which of them belong to the variadic list; those beyond the named parameters are collected into the array.[64][65]

### Spreading with `..`

`..` before an array passes the array's elements as the variadic arguments, also for polymorphic structs and procedures. It is allowed only for the variadic parameter, in any argument order, and `..` before an argument for another parameter is an error.[66][67][68]

### Restrictions

A procedure can have at most one variadic parameter, and it must be the last parameter that has no default value. A variadic type cannot be used as a return type. Parameters with default values may follow the variadic parameter; a call that omits them uses the defaults, and they can be given by name, as in `log(format, ..args, flags = .WARNING)`.[69][70][71][72]

## Errors

A call that leaves out a required argument is an error.[73][74]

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
[21]: @jblow-2015-03-10-arguments-return-values 0:02:39
[22]: @jblow-stream-2026-06-25-delivering-value-people 1:16:20
[23]: @jblow-stream-2025-03-05-finishing-reading-this-long-article-then 0:50:14
[24]: @jblow-2015-05-08-replacing-printf-part-2 1:57:19
[25]: @jblow-stream-2025-04-06-delivering-value-playtesters 0:12:34
[26]: @jblow-stream-2025-09-29-kick-out-jams 0:15:32
[27]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 1:47:55
[28]: @jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm 2:38:24
[29]: @jblow-stream-2021-06-21-morning-bugsnax 0:30:21
[30]: @jblow-stream-2019-09-04-compiler-bug-divestment-program 1:05:56
[31]: @jblow-stream-2019-01-29-demo-constructors-destructors 1:07:03
[32]: @jblow-2015-03-10-arguments-return-values 0:02:50
[33]: @jblow-2015-03-10-arguments-return-values 0:03:08
[34]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him 2:06:13
[35]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him 2:55:06
[36]: @valigo-2026-05-19-world-not-ready-jai 0:25:06
[37]: @jblow-2015-03-10-arguments-return-values 0:10:02
[38]: @jblow-2015-03-10-arguments-return-values 0:20:37
[39]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:20:48
[40]: @jblow-2015-03-10-arguments-return-values 0:20:51
[41]: @rluba/jaison
[42]: @jblow-stream-2020-06-22-programming-discussion-speed-w-special-guest 1:05:38
[43]: @jblow-2017-06-27-polymorphism-cleanup-5 0:15:58
[44]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 1:33:15
[45]: @valigo-2025-02-03-jai-programming-hunting-bugs-my-gaming 2:33:39
[46]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:06:30
[47]: @jblow-2015-03-10-arguments-return-values 0:08:36
[48]: @jblow-2015-03-10-arguments-return-values 0:08:54
[49]: @reddit-2025-05-16-why-dont-jai-users-share-their-msn1uew
[50]: @valigo-2025-10-26-native-desktop-programming-immediate-mode-ui 2:05:05
[51]: @valigo-2025-10-26-native-desktop-programming-immediate-mode-ui 2:06:30
[52]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2 3:09:01
[53]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one 0:02:03
[54]: @valigo-2025-10-26-native-desktop-programming-immediate-mode-ui 2:03:12
[55]: @valigo-2025-10-26-native-desktop-programming-immediate-mode-ui 2:04:09
[56]: @valigo-2025-10-26-native-desktop-programming-immediate-mode-ui 2:04:19
[57]: @jblow-stream-2023-06-29-try-editor-shnfl0cvy4c 0:03:17
[58]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 0:30:10
[59]: @jblow-2018-02-09-better-procedure-calls-1 0:11:25
[60]: @jblow-stream-2021-07-02-making-thing 1:22:08
[61]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:24:27
[62]: @jblow-stream-2021-03-22-making-gains 1:08:14
[63]: @jblow-2015-05-06-replacing-printf 0:03:50
[64]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:24:14
[65]: @jblow-2015-03-10-arguments-return-values 0:18:14
[66]: @jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup 0:42:00
[67]: @jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup 0:47:31
[68]: @jblow-stream-2021-06-21-morning-bugsnax 0:03:38
[69]: @jblow-stream-2021-04-28-compilerino 2:20:30
[70]: @jblow-stream-2021-07-02-making-thing 1:15:22
[71]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 3:31:21
[72]: @jblow-stream-2019-01-29-super-stream-sunday-launcher-box 2:23:51
[73]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him 2:19:54
[74]: @jblow-stream-cutting-down-trees 2:30:08
