# Directives and notes

Other `#` directives and `@` notes.

## Directives

Each directive is written as a `#` followed by a keyword. Directives take effect during compilation, and a directive can cause a procedure to be executed while the program is compiled.[1][2][3][4]

## Alignment

A declaration inside a struct body may carry `#align`, which aligns the struct's member fields, measured from the start of the struct. The argument to `#align` must be an integer, and the largest value it accepts is 4096. The example below passes a value greater than that limit.[5][6][7][8]

```jai
#align 1638234;
```

## Assertions

The `#assert` directive takes a condition. When the condition is false, the compiler rejects the build, and an assertion can appear inside a struct. Generic type parameters can be restricted by an assertion so that a parameter may take only a fixed pair of types. An assertion can compare the type of a value against a pointer type written with `#type`.[9][10][11][12][13]

## Constructors and destructors

A struct takes one `#constructor` directive, which names the procedure used to construct it. Using a non-constant struct member inside a `#destructor` can produce an error. Returning a local value that has a destructor can cause that destructor to run on the returned local.[14][15][16][17]

## Compile-time checks

The `#compile_time` directive can be used as a condition that separates code running at compile time from other code. The example below runs its block only when the code is not running at compile time.[18]

```jai
if !#compile_time {
```

## Literal and byte directives

`#char` expresses a character literal from a quoted string. A `#bytes` directive places the bytes it is given directly into the generated machine code.[19][20]

## Declaration directives

### Export and visibility

The `#program_export` directive marks a variable for export from the program. The `global` directive makes procedures public without separate header files or per-procedure visibility tags.[21][22]

### Parse and insertion

Using the parse directive yields a declaration inline. With `poke_name`, a binding appears in the target namespace exactly as though a declaration had been written there. `poke_name` also makes an operator overload available to a module that needs it.[23][24][25][26]

### Overlays and `#as` members

An `overlay` declaration overlays one struct member over another. `#overlay` places the overlaid field at the starting location of the named struct field, and it supports `using`.[27][28][29]

```jai
#overlay (r) using vec: Vector4;
```

Within a struct, `#as using` declares a `using` member. A `#as` directive on a struct field lets the containing struct be implicitly treated as that field's type, as a `using` member does.[30][31]

```jai
#as using entity: Entity;
```

## Storage directives

The `no_reset` directive places data in an executable data segment that is not cleared, so values written at compile time remain in the runtime executable. Applying `no_reset` to a struct member produces a compiler error.[32][33][34]

## Enum completeness

Writing `#complete` before an `if` that tests enum cases makes the compiler report an error for every enum value the branches leave out. The form below applies `#complete` to a comparison on `platform`.[35][36]

```jai
if #complete platform == { ... }
```

## Notes

### Syntax

A note is written as `@` followed by text, which is parsed as a string. The text ends at whitespace, or at a `)`, `]` or `}` that closes no bracket the note opened, so `@hidden)` ends a parameter list. A `(`, `[` or `{` inside the text starts a group that runs to its closing bracket, spaces included: `@note(hello world)` is one note with the text `note(hello world)`. A group must close on its line. `,` and `;` are part of the text: `@Slider,0,1,1` is one note, and `x := 1 @tag;` gives the note `tag;`, so write a space before a `,` or `;` that should end the statement or the list (the `note_ends_with_separator` lint warns). Notes are user-defined and not defined by the compiler.[37][38][39]

```jai
@v2
```

### Compile-time meaning

A note has no effect by itself. Metaprograms or runtime programs can search for notes and decide what to do based on them. At compile time, notes can be read through type information or through code structures that expose declarations.[40][41][42]

### Representation

At compile time, a note is represented as a string together with note flags, and those flags are always zero at present. Notes currently have a string structure, and string notes are not strongly typed.[43][44][45]

### Placement

Notes can be placed on any declaration, including struct members, and the parser recognizes them only in a few specific cases, with declarations as the main case. A note cannot be attached to a block. The parser does not currently accept a note on a function-call argument, and the compiler provides no way to attach notes to arbitrary expressions.[46][47][48][49][50][51]

### Struct and field notes

A field may carry several notes, and introspection can examine them so that code can act on each one. A struct note is stored as a string in the struct's notes array and is available at compile time. There is no syntax at present for adding notes to a struct that belongs to another file. The example below is an anonymous struct that carries two notes.[52][53][54][55]

```jai
struct @Gondar @Rezrov [ z := 42.0; ]
```

### Runtime availability

Notes attached to runtime type information are available at runtime when that type information is exported to the executable. Notes on local stack declarations are not available at runtime, and a note on a procedure declaration is visible only at compile time. Notes used to build runtime data structures are retained for runtime use when the compiler serializes them into the data segment.[56][57][58]

### Serialization

Serialization and deserialization both skip any struct field that carries the `@NoSerialize` note. The example below marks `wave_dir`, of type `Vector3`, as excluded from serialization.[59][60][61]

```jai
wave_dir: Vector3; @NoSerialize
```

[1]: @unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics 1:08:05
[2]: @reddit-2024-03-04-questions-directives-ktavngs
[3]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:40:09
[4]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:40:17
[5]: @valigo-2025-10-22-automatic-error-handling-crazy-jai 2:26:21
[6]: @episode-7-unions-2026-11-24-learning-jai-programming 0:09:44
[7]: @jblow-stream-2019-09-04-compiler-stuff 4:11:41
[8]: @jblow-stream-2019-09-04-compiler-stuff 4:11:49
[9]: @jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long 3:08:44
[10]: @jblow-2018-01-13-constexpr-fix-assert-fix-if-fix 1:26:46
[11]: @jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long 5:51:38
[12]: @jblow-stream-2022-03-12-ui-situation 2:05:04
[13]: @jblow-stream-2019-01-29-super-stream-sunday-launcher-box 2:33:36
[14]: @jblow-stream-2019-01-29-demo-constructors-destructors 0:36:55
[15]: @jblow-2018-05-27-serious-lambda-refactor-part-2 2:06:36
[16]: @jblow-2018-05-27-serious-lambda-refactor-part-2 0:25:08
[17]: @jblow-2018-05-27-serious-lambda-refactor-part-2 0:31:22
[18]: @jblow-2023-05-15-treemap-viewer-part-3 4:44:47
[19]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 0:36:49
[20]: @reddit-2023-02-10-transcript-december-2022-qa-j7yhgr7
[21]: @jblow-stream-2026-10-17-release-date-announced-fun-time-stream 0:12:02
[22]: @jblow-2017-01-22-demo-renamers-static-if 0:25:30
[23]: @jblow-stream-2019-09-04-compiler-big-structural-changes 3:45:53
[24]: @reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1 248
[25]: @jblow-clips-2026-11-18-jonathan-blow-why-jai-rejects-object 0:09:11
[26]: @valigo-2025-02-28-bootstrapping-my-jai-opengl-loader 1:05:50
[27]: @jblow-stream-2026-01-30-compilerino 0:44:46
[28]: @reddit-2026-03-29-does-jai-have-anything-like-bit-od43n5y
[29]: @jblow-stream-2026-02-05-value 1:20:08
[30]: @jblow-stream-2025-03-28-late-night-overhead-map-club 1:19:38
[31]: @reddit-2025-01-17-how-polymorphism-done-jai-m7l1h8k
[32]: @jblow-stream-2022-11-01-delivering-value-people 0:47:25
[33]: @jblow-stream-2023-09-12-super-morning-o-bros 0:02:06
[34]: @jblow-stream-2022-11-01-delivering-value-people 0:42:56
[35]: @steven-mccauley-2026-11-25-learning-jai-programming-episode-8 0:18:03
[36]: @valigo-2025-11-19-integrating-more-opengl-live-jai-programming 2:55:25
[37]: @jblow-stream-2021-07-21-discussion-about-notes 0:20:30
[38]: @reddit-2023-02-10-transcript-december-2022-qa-j7ybr10
[39]: @jblow-stream-2021-07-16-final-miami-bugsnax-now 0:08:40
[40]: @jblow-stream-2021-07-21-discussion-about-notes 2:58:18
[41]: @jblow-stream-2021-07-21-discussion-about-notes 0:47:08
[42]: @jblow-stream-2021-07-21-discussion-about-notes 2:58:09
[43]: @jblow-stream-2021-07-21-discussion-about-notes 1:09:47
[44]: @jblow-stream-2021-07-16-final-miami-bugsnax-now 0:08:52
[45]: @jblow-stream-2021-07-21-discussion-about-notes 1:15:01
[46]: @jblow-stream-2024-11-06-compiler-q-september-2024 1:14:24
[47]: @jblow-stream-2020-07-23-programming-more-nuggets 2:14:57
[48]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 3:19:30
[49]: @jblow-stream-2021-07-16-final-miami-bugsnax-now 0:03:42
[50]: @jblow-stream-2021-07-21-discussion-about-notes 1:05:10
[51]: @jblow-stream-2025-03-19-macrodata-refinement 2:06:16
[52]: @steven-mccauley-2026-11-25-learning-jai-programming-episode-9 0:46:53
[53]: @steven-mccauley-2026-11-25-learning-jai-programming-episode-9 0:46:43
[54]: @jblow-2017-01-29-livestream-hotloaded-variable-tweak-file 2:04:16
[55]: @jblow-stream-2021-07-21-discussion-about-notes 0:52:37
[56]: @jblow-stream-2021-07-21-discussion-about-notes 0:20:21
[57]: @jblow-stream-2021-07-21-discussion-about-notes 2:04:27
[58]: @jblow-stream-2021-07-21-discussion-about-notes 0:45:40
[59]: @jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont 0:50:04
[60]: @gist-lbp-serialization-jai-179bc2b9de
[61]: @jblow-stream-2025-03-28-late-night-overhead-map-club 2:18:58
