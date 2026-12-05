# Structs

Struct declarations, members, nesting, pointers to structs and comparison.

## Struct types

A struct is a type made of named members. Structs are first-class values, and a struct value can exist without being attached to a declaration. Jai has no class construct separate from structs, and a struct determines how the memory of its values is arranged. [@jblow-stream-2021-07-21-discussion-about-notes, 0:48:40] [@jblow-2018-02-12-game-engine-programming-editor-ui-work-vutim9k7clg, 1:51:08] [@jblow-stream-2020-06-22-compiler-lets-documenting, 0:36:43]

## Declaration

A struct type is declared by writing a name, then `::`, then the keyword `struct`, followed by a brace-delimited body of members. The same pattern is used for enum declarations. A struct declaration does not require a semicolon, and a trailing semicolon has no effect. The identifier `struct` cannot be used as a variable name. [@jblow-stream-2024-10-05-vrholio, 0:25:04] [@cakez-2024-01-05-i-made-terraria-jai-programming-language, 0:02:41] [@jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza, 2:03:52] [@jblow-2018-12-21-game-engine-programming-foundation-new-mirror, 0:10:46] [@jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i, 0:06:06]

## Members

A member is declared in the form `name: Type;`, with a colon between the name and the type and a semicolon after the type. A member's type may be a pointer type, such as `*Slide`. The example below declares a struct whose single member has the type `[] *Slide`. [@jblow-2017-08-04-slideshow-program-part-2-input-handling, 0:03:17] [@jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza, 2:03:52]

```jai
Slideshow :: struct {
    slides: [] *Slide;
}
```

Several members of the same type can be declared together, with their names separated by commas. The example below declares two `float` members in one declaration. [@jblow-2023-05-15-treemap-viewer-part-3, 3:33:00]

```jai
_11, _12 : float;
```

A struct can have another struct as a member. A struct value converts implicitly to an anonymous member declared inside that struct. [@jblow-stream-2020-06-22-compiler-lets-documenting, 1:28:21] [@jblow-2015-01-21-data-oriented-demo-soa-composition, 0:33:19]

A struct holds data only and cannot contain procedure declarations. Struct data has no private or protected form in Jai. Members cannot be inserted into a struct that has already been declared. A declaration can belong to a struct or to a lambda, but not to both. [@the-audio-programmer-2023-03-01-chowdsp-coding-livestream-5-plugin-development, 0:08:38] [@nuno-afonso-2020-01-10-joy-programming-jai-part-6-complex, 0:04:07] [@jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff, 1:40:27] [@jblow-stream-2019-01-29-night-time-compiler-improvement-stream, 0:20:20]

## Initialization

A member can have a default value. A member can also be declared with `:=`, which gives it an inferred initial value from its initializer. The example below declares such a member with the value `1.0`. [@jblow-stream-2020-06-22-compiler-lets-documenting, 1:28:24] [@jblow-stream-2025-03-05-finishing-reading-this-long-article-then, 0:50:09] [@jblow-2023-05-09-improving-invaders, 2:30:03] [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0, 2:31:59]

```jai
magnitude := 1.0;
```

Running a struct's initializer also initializes its substructs. A struct value can be initialized with a dot-prefixed aggregate literal of positional values. The example below initializes a struct value from two positional values. [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:11:55] [@jblow-2023-05-09-improving-invaders, 2:34:57] [@jblow-2014-12-11-demo-iteration-arrays-uninitialized-values-enums, 0:12:49]

```jai
.{lerp(line.x0, line.x1, t), line.y}
```

## Anonymous structs

A struct type can be declared without a name. A variable can be declared with an anonymous struct type, and an anonymous struct type can be used as a value. When an anonymous struct occurs within another construct, the compiler produces an unnamed declaration for it. [@jblow-stream-2019-01-29-compiler-progress-report-demo, 0:54:03] [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:15:39] [@valigo-2026-05-19-world-not-ready-jai, 0:33:37] [@jblow-stream-2019-01-29-compiler-debugging-maybe-optimization-2, 0:25:19]

When an anonymous struct sits within another scope, the names it contains are brought into that scope by `using`. Declaring a variable inside an anonymous struct makes it a member of that struct, and its name is linked into the enclosing struct. [@jblow-stream-2019-09-04-compiler-cleanups-restructurings-wmj36y8yuk, 0:05:35] [@wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks, 2:10:55]

An error that involves an anonymous struct names the file and line where that struct type is defined. In one anonymous-struct case the compiler reports an error rather than producing incorrect code. [@jblow-stream-2021-11-13-late-night-compiler-fixprovements, 0:21:10] [@jblow-stream-2025-02-26-delivering-value-people, 2:25:26]

## Struct bodies

A struct declaration creates a scope for its data, and the struct owns that scope. The struct describes data that could exist, not data that already exists in the program. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 2:11:51] [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 3:22:30]

The contents of a struct body are unordered, so members can refer to one another in any order. A struct declaration may refer to an entity's names as though they were top-level declarations. [@jblow-stream-2019-01-29-compiler-bug-fixin-5b0q3yi2jzy, 1:18:44] [@jblow-2023-01-29-programming-language-q-january-2023, 0:16:25]

A struct body may contain assignment statements such as `x = 5`, and `static if` is also allowed there as a statement. Within a struct body, a statement can refer to one of the struct's fields and set it. An `assert` can appear inside a struct. [@jblow-stream-2019-11-06-chillaxed-compiler-working-stream, 0:37:27] [@jblow-2018-01-13-constexpr-fix-assert-fix-if-fix, 1:05:32] [@tsoding-daily-2026-06-04-i-was-wrong-about-this-text, 0:45:45] [@jblow-stream-2019-01-29-compiler-programming-6, 1:30:40]

A struct declaration can use an `if` branch to add or remove members under a condition. A struct declaration containing an assignment that refers to a non-constant identifier produces a parse error. [@hn-2023-09-03-focus-simple-fast-text-editor-written-37368898] [@jblow-stream-2019-01-29-night-time-compiler-crash-fixes, 0:19:07]

## Type identity

Every struct declaration creates a new struct type, so two declarations need not name the same type. A struct declared in a different module with the same name and members is still a separate type. [@jblow-stream-2019-01-29-compiler-progress-report-demo, 1:25:25] [@jblow-stream-2021-11-12-compiler-fixprovements, 2:34:56] [@jblow-stream-2021-07-21-discussion-about-notes, 1:49:47]

A struct is a distinct type even when another struct has identical member types or a similar name. Struct types match only when they are exactly the same type. When a type mismatch involves same-named structs from different modules, the compiler reports their identities. [@jblow-stream-2021-11-22-if-jackass, 1:30:22] [@jblow-2018-05-29-scope-speedup-part-3, 0:26:43] [@jblow-stream-2021-03-21-morning-compiler-programming, 0:33:12] [@jblow-stream-2022-07-16-late-night-hotep-jesus-fan-club, 0:33:33]

Two anonymous struct descriptions are separate types by default, even when their members are identical. Separately written struct descriptions also differ in type by default, whether or not they look alike. [@jblow-stream-2019-01-29-compiler-progress-report-demo, 1:02:11] [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:23:48]

## Recursion and pointers

A struct may contain a field whose type is a pointer to the struct's own type. Dereferencing a pointer to a struct produces the struct value that the pointer refers to. Recursion through a value field is not supported, because a value-recursive struct would have infinite size. For the same reason, a struct cannot be declared within its own body. Mutually recursive structs cannot currently be defined. [@steven-mccauley-2026-11-23-learning-jai-programming-episode-6, 0:58:23] [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 1:22:37] [@jblow-stream-2019-09-04-compiler-cleanups-restructurings, 2:25:07] [@jblow-stream-2019-01-29-compiler-improvement-stream, 1:26:16] [@episode-7-unions-2026-11-24-learning-jai-programming, 0:07:01]

## Empty and non-instantiable structs

An empty struct declaration is accepted. A reference to an empty struct is not usable as an address for anything, and it cannot be dereferenced. A non-instantiable struct cannot be instantiated, and the compiler rejects an attempt to instantiate one. [@tsoding-daily-2025-02-14-what-if-web-was-just-simplier, 1:15:47] [@jblow-stream-2021-07-02-making-thing, 1:54:54] [@jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i, 1:34:41] [@jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i, 1:43:56]

## Passing and comparing struct values

A struct may be passed to a procedure by value. A struct passed this way cannot be modified in the procedure body. The compiler reports an error when `==` is used with struct or array types, so structs cannot be compared for equality with that operator. [@reddit-2022-05-23-some-questions-about-jai-i9os9wj] [@jblow-stream-2021-11-13-late-night-compiler-fixprovements, 1:45:39]
