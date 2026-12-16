# Type information and reflection

`Type_Info`, `type_of`, runtime type information and reflection.

## Type info records

Type info is a reduced form of a compiler type, made available to programs with implementation internals removed. Its layout is independent of how the compiler represents types internally. Each type info value is a struct whose contents describe one type. [@jblow-2017-06-27-compiler-programming-polymorphism-cleanup-3, 3:25:23] [@jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking, 3:33:10] [@jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking, 3:33:33]

The compiler keeps one type info record for each type, and type info pointers are guaranteed to be unique. Equal types therefore share a type info pointer. A user can write a type info struct by hand, and doing so creates no new type. [@jblow-stream-2021-07-21-discussion-about-notes, 2:50:21] [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:10:51] [@jblow-2017-06-27-compiler-programming-polymorphism-cleanup-3, 3:25:36]

The enum tag in a type info value identifies a general category of the type, but it is not a complete description. Types with no more specific type info subtype, such as `type` and `void`, yield a type info value that carries the tag. [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:04:02] [@jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info, 0:22:46]

### Contents

Each type info struct gives a type together with that type's runtime size. A struct's runtime size can be unset while compilation is unfinished. Type info for a struct includes information about every field. It also includes the entities that the struct and its members point to, recursively. [@valigo-2025-11-07-jai-you-dont-need-python, 0:27:37] [@tsoding-daily-2026-01-20-type-reflections-jai, 0:31:34] [@valigo-2025-11-07-jai-you-dont-need-python, 0:27:08] [@jblow-stream-2023-02-18-compiler-q-people, 1:13:34]

Integer type info records whether an integer type is signed. A struct's type info holds pointers to the struct's member functions. A procedure's type info refers to the type info of its argument types. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:29:19] [@jblow-stream-2019-09-04-learning-adts-clojure-transpiled-wasm-aws, 1:50:24] [@jblow-stream-2020-06-22-programming-discussion-making-programming, 4:29:14]

Type info is kept apart from a procedure's compiled instructions, and no direct link joins them. Each syntax tree node that a metaprogram can see carries type info that gives its result type. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 4:32:00] [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:28:56]

## Obtaining type info

### The type_info operator

`type_info` gives the narrowest subtype that fits the inspected type, so a pointer yields `type_info pointer`. For a struct, `type_info` returns a `Type_Info_Struct`, which casts implicitly to `Type_Info`. `type_info` also applies to named types. The example below obtains the type info for `Filename` and reads its `variant_of` field. [@jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info, 0:21:18] [@jblow-stream-2021-07-21-discussion-about-notes, 0:58:18] [@jblow-stream-2021-11-27-blast-processing, 1:40:00]

```jai
f := type_info(Filename);
print(f is %\n, f.variant_of);
```

### Casts to Type_Info

A constant type can be cast to a pointer to `Type_Info`. The example below casts the constant `T` to that pointer type and assigns the result to `ti`. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:13:51]

```jai
ti := T.(*Type_Info);
```

Constant casts are permitted on `Type_Info` substructs. A cast of a type into `Type_Info`, or into any other pointer type, requires the struct to be complete first, after which the compiler returns a pointer to the compile-time info. Casting `void` into `Type_Info` is rejected with an error stating it cannot be cast. A zero-valued `type` converted into `Type_Info` is meant to produce `type void`. [@jblow-stream-2025-02-26-delivering-value-people, 0:39:39] [@jblow-stream-2023-01-31-compilermans, 1:59:47] [@jblow-stream-2026-06-24-delivering-value-people, 1:13:36] [@jblow-stream-2026-06-24-delivering-value-people, 1:07:29]

### The type_of operator

`type_of` yields the type of a value. In a declaration, it can refer to the type of an argument, which makes a return type depend on that argument's type. The line below applies `type_of` to an argument named `array`. [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:19:32] [@jblow-2018-05-27-compiler-refactoring-removing-bad-thing-about, 0:05:30]

```jai
type_of array
```

A struct field declaration can use `type_of` to derive the field's type from another expression. The declaration below gives `mode` the type of `Flow_Updater.mode`. [@jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont, 0:50:04]

```jai
mode: type_of(Flow_Updater.mode) = .FLOWING_FORWARD;
```

## Reflection

Reflection lets a program examine types and walk through their members. At compile time, Jai can inspect types, create new ones, analyze them, and generate code from them. Reflection through type info structs is available at runtime and at compile time. [@hn-2023-09-03-focus-simple-fast-text-editor-written-37368898] [@tsoding-daily-2026-06-30-my-approach-parsing-command-line-arguments, 0:08:17] [@valigo-2026-05-19-world-not-ready-jai, 0:17:50]

For a struct type `T`, `type_info(T)` makes the `members` field available. `type_info` takes a type, not a value, so the type info of a value is `type_info(type_of(value))`; jaic has no `type_info_of`. That pointer, cast to `Type_Info_Struct`, gives access to the struct's type info. When metaprogramming requests the type of an expression, the compiler requires that type info exist for it. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 0:12:45] [@jblow-2015-05-08-replacing-printf-part-2, 0:18:32] [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 0:47:06]

## Runtime type info

### Types at runtime

No type is constructed while a program executes. The types of values are settled during compilation, and every type a program can express is recorded in the type info table. Struct type info is stored in that table. [@jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info, 0:34:23] [@jblow-2020-03-30-q-making-programming-language-parsers-etc, 0:46:44] [@jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove, 4:16:51]

### Availability

Type info exists at compile time, and some of it remains accessible while the program runs. Whatever can be done with type info at runtime is also possible at compile time. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:31:52] [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:37:03] [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:40:12]

The executable can embed type info for runtime use, and the same records can serve compile time and runtime. Runtime type information can describe values passed to procedures with type-safe variable arguments. Some compile-time values cannot be reached through `Type_Info`. [@tsoding-daily-2026-06-11-stealing-ideas-from-nixos, 0:11:53] [@absolute-bajoding-2026-11-13-jai-already-better-than-c, 0:02:06] [@jblow-2015-05-06-replacing-printf, 0:04:03] [@tsoding-daily-2026-01-20-type-reflections-jai, 0:57:42]

### Storage in the executable

At the close of compilation, the compiler writes type info into the executable. Addresses held in the segment that stores type info are resolved while linking, so they are usable as soon as execution starts. The segment opens with a table of references to type info records, and the variable-length records follow that table immediately. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 4:28:14] [@jblow-2020-03-30-q-making-programming-language-parsers-etc, 0:48:24] [@jblow-stream-2020-06-22-programming-discussion-making-programming, 4:28:37]

Entries of the runtime type table are chosen from the compile-time table, keeping those that could be used while the program runs. When type info is exported, only the types the program references are included, together with the types those references point to recursively. The binary also contains the type info that is queried, along with the type info reachable from it. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 0:32:18] [@reddit-2023-02-10-transcript-december-2022-qa-j7ybhgn] [@jblow-stream-2022-01-01-making-value-people, 1:34:57]

### Omission and export

Type info can be omitted from the executable while types keep working. `Type_Info` is exported to the executable by default, and the compiler can be configured not to export it. Type info can be removed from the runtime program, but it cannot be stripped at compile time. [@jblow-stream-2019-01-29-compiler-programming-5, 1:42:25] [@jblow-stream-2021-07-21-discussion-about-notes, 0:45:06] [@jblow-stream-2021-07-21-discussion-about-notes, 1:40:00] [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:08:39] [@jblow-stream-2020-06-22-metaprogramming-further-work-command-line, 0:23:48]

## Build options

When the `runtime_storageless_type_info` setting is on, a `Type` is essentially a numeric quantity rather than a reference to a Type_Info record. The setting also removes type information, so many features are unavailable. For embedded targets, a build can be set to reserve no space for runtime type information. [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 142] [@jblow-2015-05-08-replacing-printf-part-3, 1:55:03]

With runtime type info generation disabled, or with type info switched off in embedded mode, type info exists only during compilation and occupies no place in the data segment. [@jblow-2017-06-27-compiler-programming-polymorphism-cleanup-3, 3:25:23] [@jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking, 3:30:37]

## Size and diagnostics

Type info adds to the size of the finished program. The compiler reports when a struct generates a large amount of type info, and `#type_info_no_size_complaint` disables that report. Marking a struct's members with `#type_info_none` removes nearly all of their Type_Info data when that information is unneeded. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 5:02:19] [@jblow-stream-2020-12-03-programming-kompiler-kode-klean-up, 0:17:32] [@jblow-stream-2021-08-26-juicing-2, 1:15:44] [@jblow-stream-2021-08-04-harvey-dent-can-we-trust-him, 1:42:02]

## Errors

A pointer to type info that a user constructs may not correspond to any type the program knows. Values of type info that code outside the compiler produces are invalid. A pointer to type info that has no storage cannot be dereferenced. [@jblow-stream-2023-02-18-compiler-q-people, 0:31:24] [@judah-2024-07-03-random-compile-time-bindings-generator-jai, 0:28:38] [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:35:15]

Requesting type info that was omitted is a compile-time error. An error raised while generating type info is meant to halt processing that follows it. [@jblow-stream-2019-01-29-compiler-programming-5, 1:42:25] [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1, 3:03:08]

Applying `members` to type info that does not describe a struct is a compile-time error, since that type info has no such field. A non-constant struct member cannot be read through the struct's name unless an instance is supplied, and the compiler reports the attempt; `type_of(Flow_Updater.mode)` is allowed because it asks only for the member's type. [@jblow-stream-2020-06-22-metaprogramming-further-work-command-line, 0:20:44] [@jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i, 3:35:42]
