# Structs

Struct declarations, members, nesting, pointers to structs and comparison.

## Declaration syntax

A struct type is declared as a name, `:: struct`, and a braced body of members. [@jblow-stream-2025-11-27-fast-travel, 0:04:58] [@jblow-stream-2024-10-05-vrholio, 0:25:04]

```jai
Scan_Result :: struct {
    invalid_t1: float;
    invalid_t2: float;
```

A struct body may be enclosed in parentheses, as in the following declaration. [@jblow-stream-2024-09-30-overhead-mappy, 0:25:04]

```jai
Fog_Of_War_Region :: struct (
    bounds: Bounding_Box;
    state := Fog_Of_War_Region_State.FILLED;
```

A struct declaration with no members is allowed. [@tsoding-daily-2025-02-14-what-if-web-was-just-simplier, 1:15:47]

A semicolon after a struct declaration is optional and has no effect. [@jblow-2018-12-21-game-engine-programming-foundation-new-mirror, 0:10:46] [@jblow-stream-2019-01-29-late-night-pro-gramming, 0:16:17]

The identifier `struct` cannot be used as a variable name. [@jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i, 0:06:06]

## Scope

Declaring a struct opens a data scope, and the body of a struct is a scope owned by that struct. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 2:11:51] [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 3:22:30]

A struct stands for data that may be created later, not for data already present in the program. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 2:11:51]

A value stored in a struct ends its scope together with the struct. [@jblow-2015-01-21-q-after-data-oriented-demo, 0:32:20]

Names belonging to an entity can be used inside a struct declaration in the same way as top-level names. [@jblow-2023-01-29-programming-language-q-january-2023, 0:16:25]

## Members

### Fields

Each field is written as a name, a colon, and a type. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 2:07:39]

```jai
Video :: struct {
    full_px: $32;
}
```

Several fields that share a type can be declared together, with their names separated by commas. [@jblow-2023-05-15-treemap-viewer-part-3, 3:33:00]

```jai
_11, _12 : float;
```

Assignments separated by commas inside a struct are split into separate declarations that keep their source order. [@jblow-stream-2019-09-04-compiler-restructuration, 0:15:16]

Members cannot be added to a struct after it exists. [@jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff, 1:40:27]

Struct data has no private or protected access level. [@nuno-afonso-2020-01-10-joy-programming-jai-part-6-complex, 0:04:07]

### Default values

A member may take a default value, and an inferred default value is written with `:=`. [@jblow-2023-05-09-improving-invaders, 2:30:03] [@jblow-stream-2020-06-22-compiler-lets-documenting, 1:28:24]

```jai
sleep_countdown := -1.0;
```

A child struct can replace a member's default value by naming the member and giving a value. [@jblow-stream-2019-01-29-game-engine-programming-c9lffcdu4ye, 1:08:39]

### Markings and literals

A declaration may carry a marking that ties it to a struct or to a lambda, never to both. [@jblow-stream-2019-01-29-night-time-compiler-improvement-stream, 0:20:20]

A struct value can be written as a dot-prefixed aggregate literal with positional values. [@jblow-2023-05-09-improving-invaders, 2:34:57]

```jai
.{lerp(line.x0, line.x1, t), line.y}
```

## Struct bodies

Members in a struct body have no required order, and they may reference one another regardless of position. [@jblow-stream-2019-01-29-compiler-bug-fixin-5b0q3yi2jzy, 1:18:44]

A plain assignment, such as `x = 5`, and a `static if` may appear in a struct body. [@jblow-stream-2019-11-06-chillaxed-compiler-working-stream, 0:37:27] [@jblow-2018-01-13-constexpr-fix-assert-fix-if-fix, 1:05:32]

An `if` inside a struct declaration can decide whether members are included. [@hn-2023-09-03-focus-simple-fast-text-editor-written-37368898]

An `assert` is allowed in a struct body. [@jblow-stream-2019-01-29-compiler-programming-6, 1:30:40]

A metaprogram cannot modify a struct body at present. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 8:32:24]

A struct holds data and cannot declare functions. [@the-audio-programmer-2023-03-01-chowdsp-coding-livestream-5-plugin-development, 0:08:38]

The language has structs and no separate class construct. [@jblow-2018-02-12-game-engine-programming-editor-ui-work-vutim9k7clg, 1:51:08]

## Nesting and recursion

A struct can contain other structs as members. [@jblow-stream-2020-06-22-compiler-lets-documenting, 1:28:21]

Initializing a struct also initializes the structs nested inside it. [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:11:55]

A struct is implicitly converted to an anonymous member declared inside it. [@jblow-2015-01-21-data-oriented-demo-soa-composition, 0:33:19]

Containing an inner struct that has an implicit constructor makes the outer struct require one too, even when no member has a default value. [@jblow-2014-11-09-default-values-explicit-uninitialization-part-1, 0:38:12]

A field may hold a pointer to the enclosing struct type. [@steven-mccauley-2026-11-23-learning-jai-programming-episode-6, 0:58:23]

A struct cannot contain itself directly as a value, because its size would be unbounded. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 1:22:37]

No struct may be declared within its own body. [@jblow-stream-2019-09-04-compiler-cleanups-restructurings, 2:25:07]

A struct is incomplete until all of its members are complete. [@jblow-stream-2019-09-04-learning-design-patterns-webscale-big-data, 3:18:19]

Members can refer to their enclosing struct while it is still incomplete. [@jblow-2017-10-05-compiler-debugging-2, 0:49:46]

Pointers to a struct type can exist before its complete type is known, and type information for a struct can exist ahead of the struct's completion. [@jblow-2018-05-27-serious-lambda-refactor-part-2, 3:22:01] [@jblow-stream-2019-09-04-learning-design-patterns-webscale-big-data, 3:18:13]

## Anonymous structs

A struct type can be left unnamed and still serve as a value, and declaring a variable with an unnamed struct type is permitted. [@valigo-2026-05-19-world-not-ready-jai, 0:33:37] [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:15:39]

An anonymous struct that appears inside another construct gets a generated declaration that has no name. [@jblow-stream-2019-01-29-compiler-debugging-maybe-optimization-2, 0:25:19]

Type inference can produce a struct type that has no name written in the source. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 0:17:07]

Names from an anonymous struct declared in another scope become visible there through `using`. [@jblow-stream-2019-09-04-compiler-cleanups-restructurings-wmj36y8yuk, 0:05:35]

A variable placed within an anonymous struct is owned by it, and its name is linked into the enclosing struct. [@wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks, 2:10:55]

Two anonymous struct descriptions with identical members remain distinct types. [@jblow-stream-2019-01-29-compiler-progress-report-demo, 1:02:11]

## Type identity

Declaring a struct creates a new struct type, and every struct is a distinct type even if another struct has the same member types. [@jblow-stream-2019-01-29-compiler-progress-report-demo, 1:25:25] [@jblow-stream-2021-11-22-if-jackass-jtf41bsqmue, 1:30:22]

Two structs with the same name and members in different modules are distinct types. [@jblow-stream-2021-07-21-discussion-about-notes, 1:50:02] [@jblow-stream-2021-07-21-discussion-about-notes, 1:49:47]

Two struct types match only when they are one and the same type. [@jblow-stream-2021-03-21-morning-compiler-programming, 0:33:12]

The compiler does not support matching against struct values. [@jblow-stream-2021-11-13-late-night-compiler-fixprovements, 1:34:12]

## Pointers and values

A dereference of a pointer to a struct evaluates to the struct value that the pointer designates. [@episode-7-unions-2026-11-24-learning-jai-programming, 0:07:01]

An empty struct's reference cannot serve as an address and cannot be dereferenced. [@jblow-stream-2021-07-02-making-thing, 1:54:54]

The compiler may pass a struct by value, and the parameter is immutable within the procedure body. [@reddit-2022-05-23-some-questions-about-jai-i9os9wj]

A struct value is first-class, and it need not be tied to any declaration. [@jblow-stream-2021-07-21-discussion-about-notes, 0:48:40]

## Type information

The type information of a struct lists its constant members. [@jblow-stream-2020-06-22-metaprogramming-soa-stuff, 2:20:31] [@jblow-2019-11-02-implementing-user-level-soa-functionality-part, 0:48:21]

The executable contains a struct's type information, and that information has a size separate from the struct's own size. [@jblow-stream-2019-01-29-new-years-streamve-compiler-programming, 0:01:32]

A program can read a struct's members through `type_info_struct` after confirming that the type's tag marks it as a struct. [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:40:18]

Each member exposed through type information has a name and a type. [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:25:56]

While a struct's compilation is unfinished, its `runtime_size` may be unset, and then it is -1. [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js-l9xuwmbffim, 1:32:02]

## Layout and printing

A struct determines how the memory of its values is laid out. [@jblow-stream-2020-06-22-compiler-lets-documenting, 0:36:43]

A struct carries type information only when that information is kept in its data. [@reddit-2020-05-08-compiler-lets-documenting-fpwit8r]

Structs can take compile-time arguments. [@jblow-stream-2021-06-07-editing-text-files-2, 0:51:49]

The size of a nested struct can depend on its key and value type parameters. [@jblow-2016-05-07-demo-first-class-ish-types, 0:15:46]

A struct may be included in a DLL or library provided its layout satisfies strict ABI rules. [@gabriel-miranda-2026-11-02-making-ui-library-from-scratch-using, 1:17:19]

Printing a struct shows its authoritative members, not its overlaid views. [@raphael-luba-2026-05-14-jai-bindings-generator-episode-69-105-izs6htjgnxe, 1:17:47]

## Errors

Applying `==` to a struct or array operand is a compile error. [@jblow-stream-2021-11-13-late-night-compiler-fixprovements, 1:45:39]

The compiler reports a parse error for a non-constant identifier used in an assignment inside a struct declaration. [@jblow-stream-2019-01-29-night-time-compiler-crash-fixes, 0:19:07]

A non-instantiable struct cannot be instantiated, and the compiler rejects an attempt to instantiate one. [@jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i, 1:34:41] [@jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i, 1:43:56]

For a type mismatch involving same-named structs from different modules, the compiler reports each struct's identity. [@jblow-stream-2022-07-16-late-night-hotep-jesus-fan-club, 0:33:33]

An error mentioning an anonymous struct identifies the file and line of its type definition. [@jblow-stream-2021-11-13-late-night-compiler-fixprovements, 0:21:10]
