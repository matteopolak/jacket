# Type information and reflection

`Type_Info` describes a type to the program, both at compile time and while it runs.

## Type info

### Definition and records

Type info is a reduced form of the compiler's description of a type, made available to the program with the compiler's internal details left out. A type info value is a struct that describes one type. A program can declare and fill in such a struct itself, but that does not create a type.[1][2][3][4]

`Type_Info.type` is a `Type_Info_Tag` that gives the general category of a type but does not fully describe it. The compiler keeps one record for each type, so equal types share the same type info pointer, while a pointer that user code builds need not match any type the program has.[5][6][7][8]

The type info for a struct refers, recursively, to the types of its members and what those point to, including its procedure members. Other records refer onward in the same way, such as to the argument types of a procedure type.[9][10][11][12]

### Obtaining type info

`type_info(T)` gives the type info of `T` at compile time. The result is a pointer to the variant of `Type_Info` that fits the type, such as `*Type_Info_Struct`, and it converts implicitly to `*Type_Info`. The compiler completes a struct type before giving out its info.[13][14][15]

```jai
ti := type_info(T);
```

`type_info(type_of(x))` gives the type info of the type of a value `x`, and `type_info` also accepts an enum type. A constant type can instead be cast to `*Type_Info`, and the result cast to the variant.[16][17][18][19]

```jai
ti := T.(*Type_Info);
```

### Fields and substructs

`type_info` returns the most specific variant of `Type_Info` for the type, so a pointer type gives `Type_Info_Pointer`. Types such as `Type` and `void` have no variant of their own and give a plain `Type_Info` holding the tag. Integer type info records whether the integer is signed, and the info for a distinct type is a `Type_Info_Variant`, whose `variant_of` points at the base type.[20][21][22][23]

Each type info record gives the kind of the type and its size at run time. The info for a struct describes each of its members in `members`.[24][25][26]

### Compile-time and runtime availability

Type information can be used both at compile time and at run time, and anything a run-time query can do, a compile-time query can do too. All types are known to the compiler, and part of their information remains available in the running program.[27][28][29]

While compilation is unfinished, a struct's size may not be filled in yet, and not every compile-time value can be reached through `Type_Info`.[30][31]

### Runtime type creation

A running program cannot create new types: every type is fixed at compile time.[32][33]

### Embedding and storage

Type info is embedded in the executable for use at run time, and can be left out of it; at compile time it always exists. One set serves both.[34][35][36] A build can also turn type info off, and the data segment then holds none while types still work.[37][38][39]

With `Build_Options.runtime_storageless_type_info` set, a `Type` value is a number rather than a pointer to type info, and features that read type info at run time cannot be used. An `Any` still carries its type as an opaque handle that cannot be followed.[40][41][42]

The directive `#type_info_none`, written before or after a struct's braces, leaves the member records out of the struct's type info, and on a variable or a member it is an error. A warning is issued when a struct produces a large volume of `Type_Info` data, and `#type_info_no_size_complaint` turns that warning off.[43][44][45][46][47]

```jai
#type_info_no_size_complaint
```

### Executable layout

Type info is written into the binary after compilation, apart from the machine code. Pointers inside it are resolved at link time and are valid when the program starts.[48][49][50][51]

The binary holds info for the types the program refers to and those reachable from them, which adds to the size of the program.[52][53][54]

## type_of

`type_of(x)` gives the type of a value. It can be used wherever a type is expected, so a return type can follow an argument's type, and a struct member can take its type from another expression.[55][56][57]

## Reflection and metaprogramming

Reflection works through type info structs, at run time and at compile time. A type's info carries its name and, for structs and enums, the names of its members, and metaprograms can examine types and generate code from them.[58][59][60][61]

A program can walk a struct's type info at run time to list its members. Run-time type information also describes the values passed to variadic procedures.[62][63][64][65]

A syntax tree node that a metaprogram can access carries type info naming its result type. When constant evaluation replaces an expression with its value, the compiler keeps the original syntax-tree pointer, so a metaprogram can inspect the original code.[66][67]

## Errors

Asking for type info that has been left out of the executable is a compile-time error. Reading `members` from type info that is not a `Type_Info_Struct` is an error, since only that variant has the field.[68][69]

Reading a non-constant struct member through the type, without an instance, is an error. Type info that user code builds itself is not a type the compiler knows.[70][71]

[1]: @jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking 3:33:10
[2]: @jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking 3:33:33
[3]: @jblow-2017-06-27-compiler-programming-polymorphism-cleanup-3 3:25:23
[4]: @jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking 3:31:00
[5]: @jblow-2015-02-12-demo-run-time-compile-time-type 0:04:02
[6]: @jblow-stream-2021-07-21-discussion-about-notes 2:50:21
[7]: @jblow-2015-02-12-demo-run-time-compile-time-type 0:10:51
[8]: @jblow-stream-2023-02-18-compiler-q-people 0:31:24
[9]: @jblow-stream-2023-02-18-compiler-q-people 1:13:34
[10]: @jblow-stream-2019-09-04-learning-adts-clojure-transpiled-wasm-aws 1:50:24
[11]: @jblow-stream-2020-06-22-programming-discussion-making-programming 4:29:14
[12]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 1:34:37
[13]: @jblow-stream-2023-01-31-compilermans 1:59:47
[14]: @jblow-stream-2021-07-21-discussion-about-notes 0:58:18
[15]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 4:14:20
[16]: @jblow-2015-05-08-replacing-printf-part-2 0:18:32
[17]: @valigo-2025-02-22-jai-enterprise-opengl-can-we-actually 3:40:31
[18]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 4:13:51
[19]: @jblow-stream-2025-02-26-delivering-value-people 0:39:39
[20]: @jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info 0:21:18
[21]: @jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info 0:22:46
[22]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:29:19
[23]: @jblow-stream-2021-11-27-blast-processing 1:40:00
[24]: @valigo-2025-11-07-jai-you-dont-need-python 0:27:37
[25]: @valigo-2025-11-07-jai-you-dont-need-python 0:27:08
[26]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line 0:12:45
[27]: @jblow-stream-2021-12-12-delivering-value-people 0:39:04
[28]: @jblow-2015-02-12-demo-run-time-compile-time-type 0:37:03
[29]: @steven-mccauley-2026-11-22-learning-jai-programming-episode-5 0:31:52
[30]: @tsoding-daily-2026-01-20-type-reflections-jai 0:31:34
[31]: @tsoding-daily-2026-01-20-type-reflections-jai 0:57:42
[32]: @jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info 0:34:23
[33]: @jblow-2020-03-30-discussion-making-programming-language-parsers 0:30:23
[34]: @absolute-bajoding-2026-11-13-jai-already-better-than-c 0:02:06
[35]: @jblow-2015-02-12-demo-run-time-compile-time-type 0:08:39
[36]: @jblow-stream-2020-06-22-metaprogramming-further-work-command-line 0:23:48
[37]: @jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking 3:30:37
[38]: @jblow-stream-2019-01-29-compiler-programming-5 1:42:25
[39]: @jblow-stream-2021-07-21-discussion-about-notes 1:40:00
[40]: @reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1 142
[41]: @jblow-2015-02-12-demo-run-time-compile-time-type 0:35:15
[42]: @jblow-stream-2019-01-29-compiler-demo 1:05:09
[43]: @jblow-stream-2021-08-04-harvey-dent-can-we-trust-him 1:42:02
[44]: @jblow-stream-2021-08-26-juicing-2 0:50:34
[45]: @jblow-stream-2020-12-03-programming-kompiler-kode-klean-up 0:17:32
[46]: @jblow-stream-2021-08-26-juicing-2 1:15:44
[47]: @jblow-stream-2021-07-28-harvey-dent-can-we-trust-him 5:01:04
[48]: @jblow-stream-2020-06-22-programming-discussion-making-programming 4:28:14
[49]: @jblow-stream-2020-06-22-programming-discussion-making-programming 4:32:00
[50]: @jblow-2020-03-30-q-making-programming-language-parsers-etc 0:48:24
[51]: @jblow-stream-2020-06-22-programming-discussion-making-programming 4:28:37
[52]: @reddit-2023-02-10-transcript-december-2022-qa-j7ybhgn
[53]: @jblow-stream-2022-01-01-making-value-people 1:34:57
[54]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 5:02:19
[55]: @data-types-variables-2026-11-20-learning-jai-programming-episode-3 0:19:32
[56]: @jblow-2018-05-27-compiler-refactoring-removing-bad-thing-about 0:05:30
[57]: @jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont 0:50:04
[58]: @jblow-stream-2019-01-29-compiler-programming-7 3:13:47
[59]: @valigo-2026-05-19-world-not-ready-jai 0:17:50
[60]: @valigo-2026-11-27-it-doesnt-have-be-this-bad 0:04:59
[61]: @tsoding-daily-2026-06-30-my-approach-parsing-command-line-arguments 0:08:17
[62]: @hn-2023-09-03-focus-simple-fast-text-editor-written-37368898
[63]: @jblow-2023-01-29-programming-language-q-january-2023 1:34:05
[64]: @jblow-stream-2023-03-30-highlight-programming-language-q 1:34:18
[65]: @jblow-2015-05-06-replacing-printf 0:04:03
[66]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:28:56
[67]: @jblow-stream-2019-01-29-compiler-profilin 0:17:30
[68]: @jblow-stream-2021-07-21-discussion-about-notes 0:45:06
[69]: @jblow-stream-2020-06-22-metaprogramming-further-work-command-line 0:20:44
[70]: @jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i 3:35:42
[71]: @judah-2024-07-03-random-compile-time-bindings-generator-jai 0:28:38
