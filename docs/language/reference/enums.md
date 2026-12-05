# Enums

Enum declarations, values, flags and `is_set`.

## Declaration

An enum declaration uses the same syntax as a constant declaration, with its members written inside braces. [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:01:22] [@jblow-stream-2022-02-12-getrect, 1:40:00]

An enum may name its underlying integer type directly after the keyword `enum`, as in the declaration below. [@jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza, 2:03:52] [@jblow-stream-2026-06-25-delivering-value-people, 2:41:29]

```jai
speed_mod: enum u8 { NONE :: 0; FAST_HARDCODED :: 1; SLOW_SCALED :: 2; };
```

A declaration whose type is `enum` or `struct` and that has no expression does not need a semicolon. [@jblow-stream-2021-03-21-compiler-programming, 2:35:40]

## Members and values

### Values

A member may be given an explicit integer value with `::`, as in `WARRIOR :: 4;`. [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 4:43:44]

A member value must be an integer and may be written in hexadecimal, such as `0x2000`. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 2:17:09] [@jblow-2018-01-07-bug-fix-program-print-work, 0:38:18]

An enum value may be a number that no member of the enum defines. [@jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals, 0:53:31]

An enum can be given a specific size, and each member value must fit within that many bits. [@jblow-2017-10-04-compiler-debugging, 0:48:13]

### Numbering

Enum members receive integer values that start at zero and increase by one, and a member whose value is omitted is numbered automatically. [@episode-7-unions-2026-11-24-learning-jai-programming, 0:30:17] [@jblow-stream-2020-07-23-compiler-pro-gramming-code-deletion-party, 0:41:10] [@jblow-stream-2019-01-29-compiler-progress-report-demo, 0:39:46]

The value of an omitted member depends on the member before it. [@jblow-2018-01-07-compiler-debugging, 0:02:00]

A member's value may refer to an earlier member, while a reference to a later member can form a circular dependency. [@jblow-stream-2019-01-29-compiler-debugging-maybe-optimization-1, 0:05:10]

Inserting a member between existing members renumbers the implicitly numbered members after it, which can change values that serialized data holds. [@jblow-2018-09-23-game-engine-programming-particle-system-features, 1:25:11]

Without an initial value, a variable of an enum type holds the first member. [@jblow-stream-2019-01-29-compiler-progress-report-demo, 0:54:38]

### Errors

A member value too large for the enum's integer type is reported as an error. [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js-l9xuwmbffim, 1:20:38] [@jblow-stream-2020-07-23-programming-compiler-bug-hunt, 0:23:30]

A numeric constant used with an enum is checked against its range, and an out-of-range constant is an error. [@jblow-stream-2020-07-23-programming-compiler-bug-hunt, 0:49:14]

Zero is treated as in range for every enum range check. [@jblow-stream-2020-07-23-programming-compiler-bug-hunt, 1:56:10]

Undecidable results can arise when members are added to an enum after code that uses it has begun compiling. [@jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals, 0:50:04]

Referring to a name that the enum does not declare as a member is an error. [@jblow-2023-05-09-improving-invaders, 1:00:20]

Nesting one enum inside another is not supported. [@jblow-2014-11-12-namespaces-using-part-1, 0:47:05]

An enum body accepts `if` statements but not macros. [@jblow-stream-2021-03-21-compiler-programming, 1:48:27]

An enum declaration inside a scope that `static if` rejects still finishes compiling, but it is not registered with the enum. [@jblow-stream-2019-01-29-compiler-programming-3, 0:03:56]

## Scope

Each identifier in an enum body becomes a constant declaration. [@jblow-stream-2019-09-04-compiler-big-structural-changes, 3:47:01]

The scope of an enum admits only constants whose type is that enum. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 2:09:11]

Enum values are namespaced automatically and need no prefix. [@jblow-stream-2025-02-07-drilling-holes-ocean, 1:15:53]

## Anonymous enums

An unnamed enum can be defined for a single variable. [@tsoding-daily-2022-09-19-no-engine-gamedev-how-i-design, 0:14:22]

An anonymous enum declared inside a struct makes its members visible in that struct's scope. [@jblow-stream-2019-01-29-compiler-bug-fixin, 1:31:36] [@jblow-stream-2019-01-29-compiler-bug-fixin, 1:33:42]

An anonymous enum declaration makes its values available in the local scope, and no explicit `using` is needed. [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:14:57]

An anonymous enum type can be used as a type argument and is passed by value. [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:17:18]

## Member access

When the context makes the enum clear, the type name may be left out and the member written after a leading dot. [@jblow-stream-2021-03-29-compiler-thread-stuff, 1:43:08]

A leading-dot member is valid in a comparison and on the right-hand side of an assignment, as below. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 2:09:02] [@reddit-2025-05-19-why-dont-jai-users-share-their-mt38mp3]

```jai
x = .MY_ENUM_VALUE;
```

A leading-dot member cannot be used as an array index: when the subscript type is an integer, it cannot be resolved, since the compiler cannot determine the enum type. [@jblow-stream-2021-03-22-compiler-fixins, 0:41:10] [@jblow-stream-2024-11-06-compiler-q-september-2024, 2:33:26]

An enum value can index an array when its enum type is fully qualified. [@jblow-stream-2024-11-06-compiler-q-september-2024, 2:33:21]

The `enum values` loop walks the members of an enum and yields their integer values. [@tsoding-daily-2026-11-05-immediate-mode-shortcuts-system, 0:27:51] [@steven-mccauley-2026-11-25-learning-jai-programming-episode-9, 0:38:00]

Values produced by `enum_range` are integers. [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 5:16:45]

## Types and conversions

A named enum is a strict type and does not convert to another type. [@jblow-2014-10-31-demo-base-language-compile-time-execution, 0:17:24]

The compiler catches a value of one enum used where another enum's value is expected. [@jblow-2017-01-28-livestream-application-programming-menu, 2:13:15]

Assigning an integer such as `10` to a strict enum is a compile-time type mismatch error. [@jblow-2014-12-11-demo-iteration-arrays-uninitialized-values-enums, 0:48:42]

The members of an unnamed enum are loosely typed integers, so their type is inferred from where they are assigned. [@jblow-2014-10-31-demo-base-language-compile-time-execution, 0:17:10]

Each enum has a loose type, its representational type, and enum values can be cast to it. [@jblow-2014-12-11-demo-iteration-arrays-uninitialized-values-enums, 0:49:03]

Adding an integer to an enum value produces an enum value when autocast is used, and is normally an error without autocast. [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:02:05] [@jblow-stream-2019-01-29-compiler-progress-report-demo, 0:40:18]

When an enum value is compared against a concrete enum type and belongs to it, the compiler takes its type from that type. [@jblow-stream-2023-08-08-compiler, 0:48:10]

Enum values are not currently coerced to `bool`. [@jblow-2017-02-06-game-engine-programming-drop-down-console-dtu8jtguq3y, 0:14:07]

The size of an enum is not derived from its members. [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js-l9xuwmbffim, 0:24:41]

## Flags

### Declaration

A flags enum is declared with `enum_flags`, followed by its underlying integer type. [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 5:28:50] [@jblow-stream-2022-03-13-ui-situation, 2:53:48]

The declaration below gives a flags enum two members with hexadecimal values. [@jblow-stream-2026-06-25-delivering-value-people, 1:54:20]

```jai
properties: enum_flags u16 { MIRRORABLE :: 0x1; SKIPPABLE :: 0x2; }
```

### Values

Automatically assigned values in a flags enum double each time, producing powers of two. [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:03:26] [@jblow-stream-2019-01-29-compiler-progress-report-demo, 0:41:52]

An automatically assigned value in a flags enum is reported as an error when the preceding value is not a single flag. [@jblow-stream-2019-01-29-compiler-progress-report-demo, 0:44:56]

Later members may omit their values. [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 0:05:09]

### Combination and printing

A flags enum lets several values be combined with bitwise OR and held in one variable, as the `All` member below shows. [@jblow-stream-2022-03-16-packaging-situation-plus-tea, 0:51:44] [@episode-7-unions-2026-11-24-learning-jai-programming, 0:37:48]

```jai
Shading_Flag :: enum_flags s32 {
    Emissive :: 1;
    Ambient :: 2;
    Direct :: 4;
    Diffuse :: 8;
    Specular :: 16;
    All :: Emissive | Ambient | Direct | Diffuse | Specular;
}
```

A flags value prints as the set flag names separated by `|`. [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 0:08:10]

Testing a flags value as a boolean yields `true` or `false`. [@jblow-stream-2020-01-08-thanksmorning-game-programming-movement-stuff, 1:47:37]

Plain enum values are not flags, so bitwise OR does not combine them. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 5:08:56]

## Is_Set

The generated `Is_Set` value has a field for each field of the arguments struct, with the same name. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 2:19:37]

Each field of a generated `Is_Set` value is initially false. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 0:02:03]

A field is true when the user set the matching argument. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 2:21:03]
