# Type information and reflection

`Type_Info`, `type_of`, runtime type information and reflection.

## Type_Info

`Type_Info` is a struct that describes one type, and without runtime type info generation it exists only at compile time. [@jblow-2017-06-27-compiler-programming-polymorphism-cleanup-3, 3:25:23]

The tag of a `Type_Info` names a general category of its type and does not fully describe that type. [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:04:02]

`Type_Info` is a simplified export of a compiler type that leaves out internal implementation details, and it uses its own format, separate from the compiler's internal representation of types, so that changes to that representation do not break programs that read it. [@jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking, 3:33:10] [@jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking, 3:33:33]

A program may declare a `Type_Info` value by hand and fill in its fields without creating a new type. [@jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking, 3:31:00]

## Obtaining type information

Type info for a type is obtained at compile time with `type_info(T)`. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:14:20]

```jai
ti := type_info(T);
```

Applying `type_info` to a struct type returns a `Type_Info_Struct`, which can be implicitly cast to `Type_Info` and which makes `info.members` available. [@jblow-stream-2021-07-21-discussion-about-notes, 0:58:18] [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 0:12:45]

For other types, `type_info` returns the most specific subtype of `Type_Info`, such as `type_info pointer` for a pointer. [@jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info, 0:21:18]

A type with no more specific subtype, such as `type` or `void`, yields a `Type_Info` value that holds its tag. [@jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info, 0:22:46]

Applying `type_info_of` to a struct value yields type information that can be cast to a pointer to `Type_Info_Struct`. [@jblow-2015-05-08-replacing-printf-part-2, 0:18:32]

## Type_of

Applying `type_of` to a value yields that value's type. [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:19:32]

A struct field declaration can take its type from another expression through `type_of`. [@jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont, 0:50:04]

```jai
mode: type_of(Flow_Updater.mode) = .FLOWING_FORWARD;
```

A declaration may apply `type_of` to an argument so that a return type follows the argument's type. [@jblow-2018-05-27-compiler-refactoring-removing-bad-thing-about, 0:05:30]

## Casts to Type_Info

A type is a constant, so it can be cast to a pointer to `Type_Info`. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 4:13:51]

```jai
ti := T.(*Type_Info);
```

Casting a type to a pointer to `Type_Info` or to another pointer type makes the compiler ensure that a struct type is complete before the pointer is returned. [@jblow-stream-2023-01-31-compilermans, 1:59:47]

A cast applied to a `Type_Info` substruct may be constant. [@jblow-stream-2025-02-26-delivering-value-people, 0:39:39]

The type info structure for a procedure is produced by a cast from the base `Type_Info` type. [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 1:34:37]

## Runtime availability

Every type is known to the compiler at compile time, and part of its information stays accessible when the program runs. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:31:52]

Type information can be written into the executable for runtime use, and the same information serves compile time and runtime. [@absolute-bajoding-2026-11-13-jai-already-better-than-c, 0:02:06]

Type info may be read either at runtime or during compilation. [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:37:03]

Type information exists at compile time and can be removed from the runtime program, but type information used at compile time cannot be stripped. [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:08:39] [@jblow-stream-2020-06-22-metaprogramming-further-work-command-line, 0:23:48]

## Representation

The compiler gives each type exactly one type info record, so equal types share one type info pointer. [@jblow-stream-2021-07-21-discussion-about-notes, 2:50:21] [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:10:51]

A pointer to type info that a program builds itself does not necessarily refer to a type the program knows. [@jblow-stream-2023-02-18-compiler-q-people, 0:31:24]

Type info records the names of types in a program. [@valigo-2026-11-27-it-doesnt-have-be-this-bad, 0:04:59]

An integer type's info says whether that type is signed. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:29:19]

Type info for a struct covers the types that the struct points to and the types its members point to, followed recursively. [@jblow-stream-2023-02-18-compiler-q-people, 1:13:34]

Struct type info describes every field of the struct and contains pointers to the struct's member functions. [@valigo-2025-11-07-jai-you-dont-need-python, 0:27:08] [@jblow-stream-2019-09-04-learning-adts-clojure-transpiled-wasm-aws, 1:50:24]

Type info structures can reference other type info structures, as a procedure's type info does for its argument types. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 4:29:14]

Type info records the runtime size of its type. [@valigo-2025-11-07-jai-you-dont-need-python, 0:27:37]

Until compilation finishes, that runtime size can remain unset. [@tsoding-daily-2026-01-20-type-reflections-jai, 0:31:34]

## Storage and export

Type info is packed alongside the program, and it may be left out while the type keeps working. [@jblow-stream-2019-01-29-compiler-programming-5, 1:42:25]

Type info is written to the output binary once compilation reaches its end. [@jblow-2020-03-30-q-making-programming-language-parsers-etc, 0:47:08]

A type info segment opens with a table of pointers, and variable-length structures come straight after that table. [@jblow-2020-03-30-q-making-programming-language-parsers-etc, 0:47:31]

Pointers in the type info segment are resolved during linking, so they are valid when the executable starts. [@jblow-2020-03-30-q-making-programming-language-parsers-etc, 0:48:24]

A pointer to type info cannot be followed when the type info has no storage. [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:35:15]

Type info adds to the size of a Jai program. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 5:02:19]

Type info lives apart from procedure machine code, and no direct connection joins the two. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 4:32:00]

Type info is embedded in the runtime executable by default, unless the compiler is instructed to withhold it. [@jblow-stream-2021-07-21-discussion-about-notes, 1:40:00]

When type info is exported for a program, only types that program references are included, along with the types they point to, recursively. [@reddit-2023-02-10-transcript-december-2022-qa-j7ybhgn]

Queried type info and the type info reachable from it are included in the binary. [@jblow-stream-2022-01-01-making-value-people, 1:34:57]

## Special cases

### Storageless builds

With `runtime_storageless_type_info` set, the build drops type information, and many features stop working. [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 142]

In that mode, a `Type` value is in effect a number, and it is not a pointer to `Type_Info`. [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 142]

When type info is disabled for embedded builds, type info exists only at compile time and is not placed in the data segment. [@jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking, 3:30:37]

With runtime type information disabled, an `any` argument still holds an opaque handle to its type that cannot be dereferenced. [@jblow-stream-2019-01-29-compiler-demo, 1:05:09]

### Size directives

The `#type_info_none` directive on struct members removes nearly all type info for those members when it is not needed. [@jblow-stream-2021-08-04-harvey-dent-can-we-trust-him, 1:42:02]

The compiler warns when a struct produces a lot of `Type_Info` data. [@jblow-stream-2020-12-03-programming-kompiler-kode-klean-up, 0:17:32]

The `#type_info_no_size_complaint` directive silences that warning for a struct that generates a large amount of type info. [@jblow-stream-2021-08-26-juicing-2, 1:15:44]

### Bindings and modules

A DLL's types get their type info from bindings that describe them. [@jblow-stream-2022-03-16-packaging-situation-plus-tea, 2:48:21]

Definitions of type info are provided in the user-space modules of the Jai distribution. [@valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part, 1:55:29]

## Runtime type creation

Jai does not create types at runtime. [@jblow-2020-03-30-discussion-making-programming-language-parsers, 0:30:23]

Every type a program can express is fixed at compile time and stored in the type table. [@jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info, 0:34:23]

## Reflection and metaprogramming

Reflection examines types, and it lets a program go through each of their members. [@hn-2023-09-03-focus-simple-fast-text-editor-written-37368898]

Reflection at runtime and at compile time both go through `Type_Info` structs. [@valigo-2026-05-19-world-not-ready-jai, 0:17:50]

Metaprogramming in Jai works with type information at compile time and at runtime, and it can browse and change code. [@jblow-stream-2019-01-29-compiler-programming-7, 3:13:47]

Compile-time code can examine types, create new ones, and produce code from them. [@tsoding-daily-2026-06-30-my-approach-parsing-command-line-arguments, 0:08:17]

Each syntax tree node that a metaprogram can see has type info naming its result type. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:28:56]

When a metaprogram requests the type of an expression, the compiler requires that type info exist for it. [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 0:47:06]

At runtime, type info describes the values passed to a type-safe variadic procedure. [@jblow-2015-05-06-replacing-printf, 0:04:03]

## Errors

Reading `info.members` from type info that is not a struct is a compile-time error, since such type info lacks a `members` field. [@jblow-stream-2020-06-22-metaprogramming-further-work-command-line, 0:20:44]

A cast from `void` to `Type_Info` is rejected as an error. [@jblow-stream-2026-06-24-delivering-value-people, 1:13:36]

Omitting type info from the output leaves requests for it as compile-time errors. [@jblow-stream-2021-07-21-discussion-about-notes, 0:45:06]

The compiler rejects reflective access to a struct member that is not constant when no instance is supplied. [@jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i, 3:35:42]

An error raised during type info generation is intended to halt the rest of the program. [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1, 3:03:08]

Code that must compile before type information is available cannot use `type_info`. [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js-l9xuwmbffim, 1:32:02]
