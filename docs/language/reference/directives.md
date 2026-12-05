# Directives and notes

Other `#` directives and `@` notes.

## Directives

A directive begins with `#` before its keyword. [@unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics, 1:08:05]

Directives take effect during compilation. [@reddit-2024-03-04-questions-directives-ktavngs]

A directive can make the compiler execute a procedure while compiling. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:40:09]

## Alignment

The `#align` directive accepts only an integer argument, and the greatest value it accepts is 4096. [@jblow-stream-2019-09-04-compiler-stuff, 4:11:41] [@jblow-stream-2019-09-04-compiler-stuff, 4:11:49]

Inside a struct body, a declaration may carry `#align`. [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 2:26:21]

Under the `align` directive, the member fields of a struct are positioned relative to where the struct begins. [@episode-7-unions-2026-11-24-learning-jai-programming, 0:09:44]

## Struct members

### `#as`

A `#as` line may introduce a `using` declaration inside a struct, as in the following. [@jblow-stream-2025-03-28-late-night-overhead-map-club, 1:19:38]

```jai
#as using entity: Entity;
```

Placing `#as` on a struct field lets the containing struct be used implicitly as that field's type. [@reddit-2025-01-17-how-polymorphism-done-jai-m7l1h8k]

### `#overlay`

In an overlay declaration, the `#overlay` directive makes a declared field start at the same position as the struct field it names, as in the following. [@jblow-stream-2026-01-30-compilerino, 0:44:46] [@reddit-2026-03-29-does-jai-have-anything-like-bit-od43n5y]

```jai
#overlay (r) using vec: Vector4;
```

The `using` keyword is accepted with `#overlay`. [@jblow-stream-2026-02-05-value, 1:20:08]

## Constructors and destructors

A struct can name its constructor and destructor through directives instead of through procedures named after the struct. [@jblow-2017-07-10-constructors-destructors, 0:14:54]

A struct can specify one `#constructor` directive, which names the procedure used as its constructor. [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:36:55]

Returning a local value that has a destructor can run that destructor on the returned value. [@jblow-2018-05-27-serious-lambda-refactor-part-2, 0:31:22]

Within a `#destructor`, referencing a non-constant struct member can produce an error. [@jblow-2018-05-27-serious-lambda-refactor-part-2, 0:25:08]

## Compile-time directives

### `#compile_time`

A condition can test `#compile_time` to separate code that runs at compile time from other code, as in the following. [@jblow-2023-05-15-treemap-viewer-part-3, 4:44:47]

```jai
if !#compile_time {
```

### `#no_reset`

A `#no_reset` global keeps the values assigned to it during compilation in the built program. [@jblow-stream-2023-09-12-super-morning-o-bros, 0:02:06]

Data declared with `no_reset` is stored in an executable section that is not cleared, so that it can be written at compile time. [@jblow-stream-2022-11-01-delivering-value-people, 0:47:25]

Applying `no_reset` to a struct member is rejected with a compiler error. [@jblow-stream-2022-11-01-delivering-value-people, 0:42:56]

### `#bytes` and `#char`

`#bytes` places the bytes given to it into the generated machine code. [@reddit-2023-02-10-transcript-december-2022-qa-j7yhgr7]

`#char` can express a character literal, as in the following. [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 0:36:49]

```jai
#char "0"
```

## Assertions

An `#assert` may appear inside a struct body. [@jblow-2018-01-13-constexpr-fix-assert-fix-if-fix, 1:26:46]

An `#assert(false);` placed after an `@Incomplete` comment marks an implementation as unfinished, as below. [@jblow-stream-2022-03-16-packaging-situation-plus-tea, 1:28:32]

```jai
// @Incomplete
#assert(false);
```

A plain `assert` call checks a runtime condition. [@jblow-stream-2020-01-08-morning-movement-debugging, 0:05:03]

When the condition of an `#assert` is false, the compiler fails at compile time and rejects the build. [@jblow-2018-01-13-constexpr-fix-assert-fix-if-fix, 0:51:08] [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 3:08:44]

## Enum switches

Applying `#complete` to an enum `if`, as in the following, requires every case to be handled, and leaving out one case is a compiler error. [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 2:55:25]

```jai
if #complete platform == { ... }
```

## Namespaces and visibility

The `global` directive makes procedures public without requiring a separate header file or per-procedure visibility tags. [@jblow-2017-01-22-demo-renamers-static-if, 0:25:30]

A `#poke_name` makes a binding appear in the target namespace, as though declared there. [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 248]

A poke name makes an operator overload visible to a module that needs it. [@valigo-2025-02-28-bootstrapping-my-jai-opengl-loader, 1:05:50]

A parse directive yields its declaration inline. [@jblow-stream-2019-09-04-compiler-big-structural-changes, 3:45:53]

## Notes

### Syntax

A note starts with `@`, and the text after it runs to the next whitespace character. [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:55:55] [@jblow-stream-2021-07-21-discussion-about-notes, 0:20:30]

The compiler assigns no meaning to a note, because notes are defined by the user and are for the programmer, not instructions to the compiler. [@jblow-stream-2021-07-16-final-miami-bugsnax-now, 0:08:40] [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:55:55]

The content of a note is currently a string, and that string carries no strong type. [@jblow-stream-2021-07-16-final-miami-bugsnax-now, 0:08:52] [@jblow-stream-2021-07-21-discussion-about-notes, 1:15:01]

A note does nothing by itself; a metaprogram or a running program has to look it up and decide what to do. [@jblow-stream-2021-07-21-discussion-about-notes, 2:58:18]

### Attachment

A note can attach to any declaration, such as a struct member, a constant, a procedure, or a struct type. [@jblow-stream-2020-07-23-programming-more-nuggets, 2:14:57] [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:59:05]

Notes attach only to declarations, never to a block. [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 3:19:30]

Notes can currently appear only in certain locations, as the parser recognizes notes only in a few contexts, chiefly declarations. [@jblow-2020-12-06-q-programming-language-users, 2:24:56] [@jblow-stream-2021-07-16-final-miami-bugsnax-now, 0:03:42]

Notes cannot currently be attached to arbitrary expressions, and a function-call argument cannot carry a note. [@jblow-stream-2025-03-19-macrodata-refinement, 2:06:16] [@jblow-stream-2021-07-21-discussion-about-notes, 1:05:10]

A field can carry several notes, which code can examine through introspection and act on accordingly. [@steven-mccauley-2026-11-25-learning-jai-programming-episode-9, 0:46:53]

An anonymous struct can carry several notes, as in the following. [@jblow-stream-2021-07-21-discussion-about-notes, 0:52:37]

```jai
struct @Gondar @Rezrov [ z := 42.0; ]
```

There is no syntax for declaring notes on a struct defined in another file. [@jblow-2017-01-29-livestream-hotloaded-variable-tweak-file, 2:04:16]

### Compile-time and runtime access

At compile time, code can read the notes of a declaration through type information or through syntax structures that represent declarations. [@jblow-stream-2021-07-21-discussion-about-notes, 0:47:08] [@jblow-stream-2021-07-21-discussion-about-notes, 2:58:09]

Compile-time code reads a node's notes through its `notes` field. [@jblow-stream-2021-07-21-discussion-about-notes, 2:05:45]

At compile time each note is a string paired with a flags value, which is currently always zero. [@jblow-stream-2021-07-21-discussion-about-notes, 1:09:47]

A note on a procedure declaration is available at compile time and absent at runtime. [@jblow-stream-2021-07-21-discussion-about-notes, 2:04:27]

A note attached to runtime type information is available at runtime once that type information is exported into the executable. [@jblow-stream-2021-07-21-discussion-about-notes, 0:20:21]

A note on a local declaration inside a procedure is not available at runtime. [@jblow-stream-2021-07-21-discussion-about-notes, 0:20:21]

A note used to build a runtime data structure can persist into the executable when the compiler writes that structure into its data segment. [@jblow-stream-2021-07-21-discussion-about-notes, 0:45:40]

A note on a struct is kept as a string in a notes array, which is available at compile time. [@steven-mccauley-2026-11-25-learning-jai-programming-episode-9, 0:46:43]

## Note conventions

### Procedure notes

A procedure declaration can carry `@RegisterCommand` or `@PrintLike`. [@jblow-stream-2023-06-29-try-editor-shnfl0cvy4c, 0:04:48] [@jblow-stream-2023-06-29-try-editor-shnfl0cvy4c, 0:03:17]

A `@PrintLike` procedure is expected to take a format string directly ahead of its variable arguments, otherwise the checker may misread calls to it. [@jblow-2017-07-27-compiler-debugging-message-phase-loop, 0:25:39]

The `@Keymap:gameplay` note makes a procedure a gameplay keymap action, and the `@Keymap:developer` note makes a procedure a developer keymap action. [@jblow-stream-2025-03-26-you-are-educated-stupid-cannot-understand, 1:08:59]

Exporting a procedure by name is possible when it carries a gameplay key-map note, and its key binding is produced at compile time. [@jblow-stream-2021-07-21-discussion-about-notes, 0:31:12]

`@compile_time` is a syntactic decorator placed on a procedure. [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 4:17:13]

### Struct notes

A struct declaration may carry `@Shader`. [@jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza, 1:01:33]

### Field notes

Serialization and deserialization skip any struct member that carries `@NoSerialize`. [@gist-lbp-serialization-jai-179bc2b9de] [@jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont, 0:50:04]

The `@NoSerialize` note is written after the member's declaration, as in the following. [@jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont, 0:50:04]

```jai
wave_dir: Vector3; @NoSerialize
```

`@DoNotDisplay` marks a struct field so that it is not displayed. [@jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont, 0:50:04]

The `@Var` note marks each field it follows. [@jblow-stream-2022-03-16-packaging-situation-plus-tea, 0:51:44]

## Markers in comments

An `@Incomplete` marker in a comment flags code as unfinished. [@jblow-stream-2026-06-25-delivering-value-people, 1:16:20] [@jblow-stream-2019-01-29-compiler-programming-finishing-visual-studio, 0:22:43]

A `@Cleanup` marker marks the adjacent code as needing cleanup. [@jblow-stream-2022-03-14-ui-situation, 3:20:00]

`@Hack` flags a workaround. [@jblow-stream-2025-04-19-ball-passing, 1:15:45]

`@Temporary` marks code as temporary. [@jblow-stream-2023-09-07-late-night-tired-sokoban-error-log, 1:40:09] [@jblow-stream-2025-03-28-late-night-overhead-map-club, 2:18:58]

A `@Robustness` note can mark a location in code as robustness-related. [@jblow-stream-2026-06-25-delivering-value-people, 1:38:02]
