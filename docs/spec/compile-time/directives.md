# Directives and notes

Other `#` directives and `@` notes.

## Directives

Each directive is written as a `#` followed by a name. Directives take effect during compilation, and a directive can cause a procedure to be executed while the program is compiled.[1][2][3][4]

## Alignment

A struct member declaration may end with `#align`, which aligns that member, measured from the start of the struct. The argument to `#align` must be an integer, and the largest value it accepts is 4096.[5][6][7][8]

```jai
S :: struct {
    flag:  u8;
    value: int #align 64;
}
```

## Assertions

The `#assert` directive takes a condition. When the condition is false, the compiler rejects the build, and an assertion can appear inside a struct. An assertion can restrict a polymorphic type parameter, for example to one of two types.[9][10][11][12]

## Compile-time checks

The `#compile_time` directive can be used as a condition that separates code running at compile time from other code. The example below runs its block only when the code is not running at compile time.[13]

```jai
if !#compile_time {
    print("running\n");
}
```

## Literal and byte directives

`#char` expresses a character literal from a quoted string. A `#bytes` directive places the bytes it is given directly into the generated machine code.[14][15]

## Declaration directives

### Export and visibility

The `#program_export` directive marks a procedure or global variable for export from the program.[16]

### `#poke_name`

`#poke_name Module name;` makes `name` visible inside the imported module `Module`, as though it were declared there. This is also how an operator overload reaches a module that needs it.[17][18][19]

### Overlays and `#as` members

`#overlay (member)` places a declaration at the start of the named struct member, so the two share memory. It can be combined with `using`.[20][21][22]

```jai
#overlay (r) using vec: Vector4;
```

`#as` on a struct member lets a value of the containing struct be used where the member's type is expected. `#as using` also brings the member's names into the struct.[23][24]

```jai
#as using entity: Entity;
```

## Storage directives

The `#no_reset` directive places a global variable in an executable data segment that is not cleared, so values written at compile time remain in the runtime executable. Applying `#no_reset` to a struct member produces a compiler error.[25][26][27]

## Enum completeness

Writing `#complete` before an `if` that tests enum cases makes the compiler report an error for every enum value the branches leave out. The form below applies `#complete` to a comparison on `platform`.[28][29]

```jai
if #complete platform == { ... }
```

## Notes

### Syntax

A note is written as `@` followed by text, which is parsed as a string. The text ends at whitespace, or at a `)`, `]` or `}` that closes no bracket the note opened, so `@hidden)` ends a parameter list. A `(`, `[` or `{` inside the text starts a group that runs to its closing bracket, spaces included: `@note(hello world)` is one note with the text `note(hello world)`. A group must close on its line. `,` and `;` are part of the text: `@Slider,0,1,1` is one note, and `x := 1 @tag;` gives the note `tag;`, so write a space before a `,` or `;` that should end the statement or the list (the `note_ends_with_separator` lint warns). Notes are user-defined and not defined by the compiler.[30][31][32]

```jai
@v2
```

[Metaprogram extensions](../extensions/metaprogram-extensions.md#quotes-in-notes): quotes in notes.

### Compile-time meaning

A note has no effect by itself. Metaprograms or runtime programs can search for notes and decide what to do based on them. At compile time, notes can be read through type information or through code structures that expose declarations.[33][34][35]

### Representation

At compile time, a note is represented as a string together with note flags, and those flags are zero. Notes are not strongly typed.[36][37][38]

### Placement

Notes go on declarations, struct members included. A note cannot be attached to a block. The parser does not currently accept a note on a function-call argument, and the compiler provides no way to attach notes to arbitrary expressions.[39][40][41][42][43][44]

### Struct and field notes

A field may carry several notes, and introspection can examine them so that code can act on each one. A struct note is stored as a string in the struct's notes array and is available at compile time. There is no syntax at present for adding notes to a struct that belongs to another file. The example below is a struct that carries two notes.[45][46][47][48]

```jai
T :: struct @Gondar @Rezrov { z := 42.0; }
```

### Runtime availability

Notes attached to runtime type information are available at runtime when that type information is exported to the executable. Notes on local stack declarations are not available at runtime, and a note on a procedure declaration is visible only at compile time.[49][50][51]

### Serialization

Serialization and deserialization both skip any struct field that carries the `@NoSerialize` note. The example below marks `wave_dir`, of type `Vector3`, as excluded from serialization.[52][53][54]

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
[13]: @jblow-2023-05-15-treemap-viewer-part-3 4:44:47
[14]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 0:36:49
[15]: @reddit-2023-02-10-transcript-december-2022-qa-j7yhgr7
[16]: @jblow-stream-2026-10-17-release-date-announced-fun-time-stream 0:12:02
[17]: @reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1 248
[18]: @jblow-clips-2026-11-18-jonathan-blow-why-jai-rejects-object 0:09:11
[19]: @valigo-2025-02-28-bootstrapping-my-jai-opengl-loader 1:05:50
[20]: @jblow-stream-2026-01-30-compilerino 0:44:46
[21]: @reddit-2026-03-29-does-jai-have-anything-like-bit-od43n5y
[22]: @jblow-stream-2026-02-05-value 1:20:08
[23]: @jblow-stream-2025-03-28-late-night-overhead-map-club 1:19:38
[24]: @reddit-2025-01-17-how-polymorphism-done-jai-m7l1h8k
[25]: @jblow-stream-2022-11-01-delivering-value-people 0:47:25
[26]: @jblow-stream-2023-09-12-super-morning-o-bros 0:02:06
[27]: @jblow-stream-2022-11-01-delivering-value-people 0:42:56
[28]: @steven-mccauley-2026-11-25-learning-jai-programming-episode-8 0:18:03
[29]: @valigo-2025-11-19-integrating-more-opengl-live-jai-programming 2:55:25
[30]: @jblow-stream-2021-07-21-discussion-about-notes 0:20:30
[31]: @reddit-2023-02-10-transcript-december-2022-qa-j7ybr10
[32]: @jblow-stream-2021-07-16-final-miami-bugsnax-now 0:08:40
[33]: @jblow-stream-2021-07-21-discussion-about-notes 2:58:18
[34]: @jblow-stream-2021-07-21-discussion-about-notes 0:47:08
[35]: @jblow-stream-2021-07-21-discussion-about-notes 2:58:09
[36]: @jblow-stream-2021-07-21-discussion-about-notes 1:09:47
[37]: @jblow-stream-2021-07-16-final-miami-bugsnax-now 0:08:52
[38]: @jblow-stream-2021-07-21-discussion-about-notes 1:15:01
[39]: @jblow-stream-2024-11-06-compiler-q-september-2024 1:14:24
[40]: @jblow-stream-2020-07-23-programming-more-nuggets 2:14:57
[41]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 3:19:30
[42]: @jblow-stream-2021-07-16-final-miami-bugsnax-now 0:03:42
[43]: @jblow-stream-2021-07-21-discussion-about-notes 1:05:10
[44]: @jblow-stream-2025-03-19-macrodata-refinement 2:06:16
[45]: @steven-mccauley-2026-11-25-learning-jai-programming-episode-9 0:46:53
[46]: @steven-mccauley-2026-11-25-learning-jai-programming-episode-9 0:46:43
[47]: @jblow-2017-01-29-livestream-hotloaded-variable-tweak-file 2:04:16
[48]: @jblow-stream-2021-07-21-discussion-about-notes 0:52:37
[49]: @jblow-stream-2021-07-21-discussion-about-notes 0:20:21
[50]: @jblow-stream-2021-07-21-discussion-about-notes 2:04:27
[51]: @jblow-stream-2021-07-21-discussion-about-notes 0:45:40
[52]: @jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont 0:50:04
[53]: @gist-lbp-serialization-jai-179bc2b9de
[54]: @jblow-stream-2025-03-28-late-night-overhead-map-club 2:18:58
