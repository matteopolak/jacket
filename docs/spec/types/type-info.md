# Type information and reflection

`Type_Info`, `type_of`, runtime type information and reflection.

## Type info

### Definition and records

Type info is an exported, reduced form of a compiler type, and it leaves out the compiler's internal details. It uses a format of its own, distinct from how the compiler represents types internally. A type info value is a struct whose role is to describe one type, and a program can declare and fill out such a struct without creating a new type.[1][2][3][4]

The `Type_Info` enum gives the general category of a type but does not fully describe it. The compiler keeps one type info record for each type, and equal types share the same type info pointer. A pointer to type info made by user code need not match any type the program knows.[5][6][7][8]

The type info for a struct reaches, recursively, the entities that the struct and its members point to, and it holds pointers to the struct's member functions. Each structure may hold references to further structures, such as the argument types of a procedure. The type info of a procedure is produced by a cast from the general base type.[9][10][11][12]

### Obtaining type info

Casting a type to `Type_Info` or another pointer type makes the compiler complete the struct type before it returns a pointer to the type's compile-time info. A `type_info` applied to a struct yields a `Type_Info_Struct`, which implicitly casts to `Type_Info`. Type info for a type is obtained at compile time with `type_info(T)`.[13][14][15]

```jai
ti := type_info(T);
```

`type_info` applied to the type of a struct value yields that type's info, and casting the result to a pointer to `Type_Info_Struct` accesses the struct's type information. `type_info` also accepts an enum name. A constant type can instead be cast to a pointer to `Type_Info`, and the substructs of `Type_Info` can be reached through constant casts.[16][17][18][19]

```jai
ti := T.(*Type_Info);
```

### Fields and substructs

`type_info` returns the most specific substruct of `Type_Info` available for the type it inspects, so a pointer yields the pointer substruct. Types such as `type` and `void` have no more specific substruct, and they yield a `Type_Info` value holding the tag. Integer type info records whether the integer is signed. Type info exposes a `variant_of` field.[20][21][22][23]

Each type info struct gives the type and the size it has at runtime. The info for a struct describes each of its fields. When `T` is a struct, `type_info(T)` yields type info whose `info.members` field is available.[24][25][26]

### Compile-time and runtime availability

Type information can be used at compile time, and it can also be used at runtime. Whatever a runtime query can do, a compile-time query can do as well. All types are known to the compiler at compile time, and part of the type information stays accessible when the program runs.[27][28][29]

A struct's runtime size may be unset at compile time while compilation is unfinished. Certain compile-time values cannot be reached via `Type_Info`. Even a type that stands for a table shows up as a struct in type info.[30][31][32]

### Runtime type creation

A running program cannot make new types. Each type a program can express is fixed at compile time, and the type info table holds a representation of it.[33][34]

### Embedding and storage

Type info may be embedded in the executable for use at runtime, and one set of type info serves both compile time and runtime. Type info exists at compile time and may be stripped from the runtime output. At compile time itself, it cannot be stripped.[35][36][37]

In embedded mode, type info may be turned off. In that case it exists only at compile time, and the executable's data segment does not hold it. Type info is packed alongside the program and can be omitted while the types keep working. `Type_Info` is written into the runtime executable, except when the compiler is directed to skip it.[38][39][40]

With `Build_Options.runtime_storageless_type_info` enabled, a `Type` value is essentially a number, not a pointer to `Type_Info`. Turning it on strips type information, so many features cannot be used. A type info pointer cannot be dereferenced without storage. When runtime type info is disabled, an `Any` argument still holds type info as an opaque handle, and that handle cannot be followed to read the type.[41][42][43]

On a struct, written before or after its braces, the directive `#type_info_none` leaves the member records out of the struct's type info. On a variable or a member it is an error. A warning is issued when a struct produces a large volume of `Type_Info` data. The directive `#type_info_no_size_complaint` turns that warning off.[44][45][46][47][48]

```jai
#type_info_no_size_complaint
```

### Executable layout

Type info is written out into the binary once compilation finishes, and it is kept apart from the machine code of procedures, with no direct link to that code. Pointers stored in the type info segment are resolved while linking, and they are valid once the executable begins. In the type info segment, pointers to type info records come first, and the variable-length records follow them directly.[49][50][51][52]

Exported type info covers only the types a program refers to, along with the types those reach through pointers, recursively. The compiler includes type info that is queried, together with whatever it reaches, in the binary. Type info adds to the size of a program.[53][54][55]

## type_of

`type_of` gives the type of a value. A declaration may use `type_of` on an argument, so that its result type is derived from that argument. A struct field can take its type from another expression through `type_of`.[56][57][58]

## Reflection and metaprogramming

Reflection is available at runtime and at compile time through type info structs. A program's types each come with type info, which carries their names and values. At compile time, metaprograms may examine types, create new ones, analyse them, and emit code derived from them.[59][60][61][62]

Type info of a struct can be inspected at runtime to enumerate its members. A struct's type info may sit inside the binary and be read once `main` has started. Runtime type information also describes values passed to type-safe variable-argument procedures.[63][64][65][66]

A syntax tree node that a metaprogram can access carries type info naming its result type. When constant evaluation replaces an expression with its value, the compiler keeps the original syntax-tree pointer, so a metaprogram can inspect the original code.[67][68]

## Errors

A cast of `void` to `Type_Info` is rejected with a cannot-cast diagnostic. Requesting type info for a type when that info has been omitted from the executable is a compile-time error. Accessing `info.members` on type info that is not `type_info_struct` is a compile-time error, since such type info lacks a `members` field.[69][70][71]

If a non-constant struct member is referenced through reflection without an instance, the compiler reports it. An error raised while type info is generated is meant to halt compilation of what follows. Type info values that user code builds outside the compiler are invalid.[72][73][74]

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
[32]: @tsoding-daily-2026-01-20-type-reflections-jai 0:39:35
[33]: @jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info 0:34:23
[34]: @jblow-2020-03-30-discussion-making-programming-language-parsers 0:30:23
[35]: @absolute-bajoding-2026-11-13-jai-already-better-than-c 0:02:06
[36]: @jblow-2015-02-12-demo-run-time-compile-time-type 0:08:39
[37]: @jblow-stream-2020-06-22-metaprogramming-further-work-command-line 0:23:48
[38]: @jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking 3:30:37
[39]: @jblow-stream-2019-01-29-compiler-programming-5 1:42:25
[40]: @jblow-stream-2021-07-21-discussion-about-notes 1:40:00
[41]: @reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1 142
[42]: @jblow-2015-02-12-demo-run-time-compile-time-type 0:35:15
[43]: @jblow-stream-2019-01-29-compiler-demo 1:05:09
[44]: @jblow-stream-2021-08-04-harvey-dent-can-we-trust-him 1:42:02
[45]: @jblow-stream-2021-08-26-juicing-2 0:50:34
[46]: @jblow-stream-2020-12-03-programming-kompiler-kode-klean-up 0:17:32
[47]: @jblow-stream-2021-08-26-juicing-2 1:15:44
[48]: @jblow-stream-2021-07-28-harvey-dent-can-we-trust-him 5:01:04
[49]: @jblow-stream-2020-06-22-programming-discussion-making-programming 4:28:14
[50]: @jblow-stream-2020-06-22-programming-discussion-making-programming 4:32:00
[51]: @jblow-2020-03-30-q-making-programming-language-parsers-etc 0:48:24
[52]: @jblow-stream-2020-06-22-programming-discussion-making-programming 4:28:37
[53]: @reddit-2023-02-10-transcript-december-2022-qa-j7ybhgn
[54]: @jblow-stream-2022-01-01-making-value-people 1:34:57
[55]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 5:02:19
[56]: @data-types-variables-2026-11-20-learning-jai-programming-episode-3 0:19:32
[57]: @jblow-2018-05-27-compiler-refactoring-removing-bad-thing-about 0:05:30
[58]: @jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont 0:50:04
[59]: @jblow-stream-2019-01-29-compiler-programming-7 3:13:47
[60]: @valigo-2026-05-19-world-not-ready-jai 0:17:50
[61]: @valigo-2026-11-27-it-doesnt-have-be-this-bad 0:04:59
[62]: @tsoding-daily-2026-06-30-my-approach-parsing-command-line-arguments 0:08:17
[63]: @hn-2023-09-03-focus-simple-fast-text-editor-written-37368898
[64]: @jblow-2023-01-29-programming-language-q-january-2023 1:34:05
[65]: @jblow-stream-2023-03-30-highlight-programming-language-q 1:34:18
[66]: @jblow-2015-05-06-replacing-printf 0:04:03
[67]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:28:56
[68]: @jblow-stream-2019-01-29-compiler-profilin 0:17:30
[69]: @jblow-stream-2026-06-24-delivering-value-people 1:13:36
[70]: @jblow-stream-2021-07-21-discussion-about-notes 0:45:06
[71]: @jblow-stream-2020-06-22-metaprogramming-further-work-command-line 0:20:44
[72]: @jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i 3:35:42
[73]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1 3:03:08
[74]: @judah-2024-07-03-random-compile-time-bindings-generator-jai 0:28:38
