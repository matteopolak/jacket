# Directives and notes

Other `#` directives and `@` notes.

## Directives

### Form

A directive is written as `#` followed by a tag. Each directive has its own action, and directives take effect at compile time. [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 3:17:16] [@unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics, 1:08:05] [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:40:17] [@reddit-2024-03-04-questions-directives-ktavngs]

### Literals

`#bytes` places the given raw bytes straight into the emitted machine code. `#char` expresses a character literal. The following applies `#char` to `"0"`. [@reddit-2023-02-10-transcript-december-2022-qa-j7yhgr7] [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 0:36:49]

```jai
#char "0"
```

### Conditionals

`#compile_time` can be used as a condition that separates compile-time code from other code. The following negates it inside an `if`. [@jblow-2023-05-15-treemap-viewer-part-3, 4:44:47]

```jai
if !#compile_time {
```

On an `if` over enum cases, `#complete` requires every case to be handled, and omitting a single case is a compiler error. The following applies `#complete` to an `if` over `platform`. [@steven-mccauley-2026-11-25-learning-jai-programming-episode-8, 0:18:03] [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 2:55:25] [@reddit-2023-02-10-transcript-december-2022-qa-j7ycx8x]

```jai
if #complete platform == { ... }
```

### Assertions

`#assert` checks a condition at compile time. When the condition is false, the compiler fails and rejects the build. A condition can compare values, and `#assert` also works inside structs. The following asserts that the count equals `Action_Icon.NUM_VALUES`. [@jblow-2018-01-13-constexpr-fix-assert-fix-if-fix, 0:51:08] [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 3:08:44] [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 5:51:38] [@jblow-2018-01-13-constexpr-fix-assert-fix-if-fix, 1:26:46]

```jai
#assert action_icon_names.count == Action_Icon.NUM_VALUES;
```

A condition can also test a type. The following compares `type_of(info)` with `#type *Type_Info_Struct`. [@jblow-stream-2019-01-29-super-stream-sunday-launcher-box, 2:33:36]

```jai
#assert(type_of(info) == #type *Type_Info_Struct);
```

A generic type parameter can be constrained with `#assert`. The following restricts `T` to `Vector3` or `Vector4`. [@jblow-stream-2022-03-12-ui-situation, 2:05:04]

```jai
#assert (T == Vector3) || (T == Vector4);
```

### Struct directives

On a struct field, `#as` lets the containing struct stand in implicitly for the field's type. Inside a struct body, `#as using` declares a `using` member. The following declares `entity` with type `Entity` using `#as using`. [@reddit-2025-01-17-how-polymorphism-done-jai-m7l1h8k] [@jblow-stream-2025-03-28-late-night-overhead-map-club, 1:19:38]

```jai
#as using entity: Entity;
```

A struct may name its constructor with `#constructor` instead of naming a procedure after the struct. A struct has one constructor directive, which names the procedure used as its constructor. [@jblow-2017-07-10-constructors-destructors, 0:14:54] [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:36:55] [@jblow-2018-05-27-serious-lambda-refactor-part-2, 2:06:36]

A struct may specify its destructor with the `#destructor` directive. A destructor that uses a non-constant struct member can produce an error naming that member. Returning a local value whose type has a destructor can trigger that destructor on the returned value. [@jblow-2017-07-10-constructors-destructors, 0:14:54] [@jblow-2018-05-27-serious-lambda-refactor-part-2, 0:25:08] [@jblow-2018-05-27-serious-lambda-refactor-part-2, 0:31:22]

### Layout

`#align` sets the alignment of each member of a struct, measured from where the struct begins. It may be written within a declaration in a struct body. Its argument must be an integer. The following passes a non-integer argument, `16.3`, to `#align`. [@episode-7-unions-2026-11-24-learning-jai-programming, 0:09:44] [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 2:26:21] [@jblow-stream-2019-09-04-compiler-stuff, 4:11:41]

```jai
#align 16.3;
```

An alignment argument can be at most 4096, and larger values are not accepted. The following passes 1638234 to `#align`, a value above that limit. [@jblow-stream-2019-09-04-compiler-stuff, 4:11:49]

```jai
#align 1638234;
```

An `#overlay` declaration places one struct member over another, so the overlaid field begins at the location of the named field. `#overlay` supports `using`. The following overlays `r` with `vec`, which is declared with `using` as a `Vector4`. [@jblow-stream-2026-01-30-compilerino, 0:44:46] [@reddit-2026-03-29-does-jai-have-anything-like-bit-od43n5y] [@jblow-stream-2026-02-05-value, 1:20:08]

```jai
#overlay (r) using vec: Vector4;
```

### Storage

Storage for a `#no_reset` declaration lives in part of the executable's data that is never cleared, so compile-time code can write to it. A value given to a `#no_reset` global during compilation persists into the runtime executable. Unless a declaration uses `#run`, the compiler resets each variable to its default value. An error is reported when `#no_reset` is applied to a struct member. [@jblow-stream-2022-11-01-delivering-value-people, 0:47:25] [@jblow-stream-2023-09-12-super-morning-o-bros, 0:02:06] [@valigo-2025-10-19-test-runner-from-scratch-advanced, 1:18:14] [@jblow-stream-2022-11-01-delivering-value-people, 0:42:56]

### Namespaces and export

`#poke_name` takes a declaration and adds a binding to another namespace, as if the declaration had been written there. It can expose an operator overload to a module that requires it. [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 248] [@jblow-clips-2026-11-18-jonathan-blow-why-jai-rejects-object, 0:09:11] [@valigo-2025-02-28-bootstrapping-my-jai-opengl-loader, 1:05:50]

`#program_export` designates a variable as exported out of the program. The following exports an `s32` variable with the value 1. [@jblow-stream-2026-10-17-release-date-announced-fun-time-stream, 0:12:02]

```jai
#program_export NvOptimusEnablement: s32 = 1;
```

### Other directives

The `global` directive makes procedures public, so header files and per-procedure visibility tags are not needed. The `parse` directive returns a declaration in place where it is written. [@jblow-2017-01-22-demo-renamers-static-if, 0:25:30] [@jblow-stream-2019-09-04-compiler-big-structural-changes, 3:45:53]

## Notes

### Form

A note is written as `@` followed by a string that runs up to the next whitespace. The data in a note has a type, which is separate from the types used when declaring variables. Notes are defined by the user rather than by the compiler, and note text is a string that is not strongly typed. The following is a note whose text is `v2`. [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:55:55] [@jblow-stream-2021-07-21-discussion-about-notes, 2:43:47] [@jblow-stream-2021-07-16-final-miami-bugsnax-now, 0:08:40] [@jblow-stream-2021-07-21-discussion-about-notes, 1:15:01] [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line-twqxtf7vfzk, 0:13:55] [@jblow-stream-2021-07-21-discussion-about-notes, 0:20:30]

```jai
@v2
```

### Placement

A note can be placed on any declaration, including procedure and struct declarations, constants, and struct members. A note cannot be attached to a block. Notes are parsed in only a few cases, and declarations are the main one. [@jblow-stream-2020-07-23-programming-more-nuggets, 2:14:57] [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:59:05] [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 3:19:30] [@jblow-stream-2021-07-16-final-miami-bugsnax-now, 0:03:42] [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 6:42:56]

A note cannot be attached to a function-call argument. The compiler provides no way to attach a note to an arbitrary expression. [@jblow-2020-12-06-q-programming-language-users, 2:24:56] [@jblow-2020-12-06-q-programming-language-users, 2:24:50] [@jblow-stream-2021-07-21-discussion-about-notes, 1:05:10] [@jblow-stream-2025-03-19-macrodata-refinement, 2:06:16]

### Meaning

A note has no effect by itself. Metaprograms and runtime programs can find notes and choose an action depending on them. [@jblow-stream-2021-07-21-discussion-about-notes, 2:58:18]

### Visibility

During compilation, a note can be read from type information, or from code structures that keep declarations together with their notes. Compile-time code can see a note placed on a procedure declaration, but runtime code cannot. A note on a local declaration inside a procedure is not available at runtime, since the information about that declaration is not carried into the runtime program. [@jblow-stream-2021-07-21-discussion-about-notes, 0:47:08] [@jblow-stream-2021-07-21-discussion-about-notes, 2:58:09] [@jblow-stream-2021-07-21-discussion-about-notes, 2:04:27] [@jblow-stream-2021-07-21-discussion-about-notes, 0:20:21]

Type information that is exported to the executable carries its notes into the runtime program. Runtime data structures built from notes at compile time keep those notes when the compiler writes them to the executable's data. At runtime, notes can also be read through the usual introspection mechanism. [@jblow-stream-2021-07-21-discussion-about-notes, 0:20:21] [@jblow-stream-2021-07-21-discussion-about-notes, 0:45:40] [@jblow-stream-2019-01-29-game-engine-programming-undo-system-rewrite, 2:14:45]

At compile time, a note is held as string data together with flag bits, and those bits are presently always zero. A field can carry several notes, and introspection can examine each of them. [@jblow-stream-2021-07-21-discussion-about-notes, 1:09:47] [@steven-mccauley-2026-11-25-learning-jai-programming-episode-9, 0:46:53]

### Procedure and keymap notes

`@PrintLike` can annotate a procedure declaration, and such a procedure should have its format string placed directly before its variable arguments, since otherwise the checker may become confused. `@RegisterCommand` can annotate a procedure declaration, and doing so registers that procedure as a command. Metaprogramming can also generate debug commands for every procedure carrying the `@console_command` note. [@jblow-stream-2023-06-29-try-editor-shnfl0cvy4c, 0:03:17] [@jblow-2017-07-27-compiler-debugging-message-phase-loop, 0:25:39] [@jblow-stream-2023-06-29-try-editor-shnfl0cvy4c, 0:04:48] [@jblow-stream-2025-03-26-you-are-educated-stupid-cannot-understand, 1:08:59] [@reddit-2026-11-11-sell-me-jai-19shfl0t9dx36]

Tagging a procedure with a gameplay keymap note makes it exportable by name as a key binding, and the compiler generates that binding during compilation. The `@Keymap:developer` note sets a procedure up as an action in the developer keymap. [@jblow-stream-2021-07-21-discussion-about-notes, 0:31:12] [@jblow-stream-2025-03-26-you-are-educated-stupid-cannot-understand, 1:08:59]

### Comment notes

Some note names are written in comments. `@Incomplete` marks code as incomplete, `@Cleanup` marks adjacent code for a cleanup task, and `@Hack` marks a workaround. `@Feature` marks a feature request, and `#assert(false);` is used as a placeholder where an implementation is incomplete. [@jblow-stream-2025-04-19-ball-passing, 1:16:09] [@jblow-stream-2022-03-14-ui-situation, 3:20:00] [@jblow-stream-2025-04-19-ball-passing, 1:15:45] [@jblow-stream-2022-07-07-bananas-resurrections, 1:22:04] [@jblow-stream-2022-03-16-packaging-situation-plus-tea, 1:28:32]

`@Hardcoded` marks a value that is hardcoded in the source, and `@Temporary` marks code as temporary. `@Robustness` can annotate a code location with a robustness-related note. [@jblow-stream-2020-12-04-programming-oceananigans-8, 1:15:49] [@jblow-stream-2023-09-07-late-night-tired-sokoban-error-log, 1:40:09] [@jblow-stream-2026-06-25-delivering-value-people, 1:38:02]

### Struct and field notes

Notes on a struct are held as strings in an array belonging to the struct, and they can be read at compile time. The following declares an anonymous struct with the notes `@Gondar` and `@Rezrov`. [@steven-mccauley-2026-11-25-learning-jai-programming-episode-9, 0:46:43] [@jblow-stream-2021-07-21-discussion-about-notes, 0:52:37]

```jai
struct @Gondar @Rezrov [ z := 42.0; ]
```

Marking a struct member with `@NoSerialize` keeps it out of both serialization and deserialization. A struct field carrying `@DoNotDisplay` is hidden from display. The following marks the member `splashes` with `@NoSerialize`. [@gist-lbp-serialization-jai-179bc2b9de] [@jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont, 0:50:04] [@jblow-stream-2025-03-28-late-night-overhead-map-club, 2:18:58]

```jai
splashes: [MAX_TURBULENCE_SPLASHES] Turbulence_Splash; @NoSerialize
```
