# Enums

Enum declarations, values, flags and `is_set`.

## Declaration

### Form and members

An enum takes the form of a name, `::`, the keyword `enum`, and a braced list of members. Each member ends with a semicolon, and members are written with the syntax of constant declarations. A member without an explicit value is numbered from the value of the preceding member, and the first member of an enum with no assigned values is zero. An enum's default is the member listed first. The following declaration has three members without explicit values, so they take the values 0, 1 and 2. [@cakez-2024-01-05-i-made-terraria-jai-programming-language, 0:02:30] [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:01:22] [@jblow-2018-01-07-compiler-debugging, 0:02:00] [@episode-7-unions-2026-11-24-learning-jai-programming, 0:30:17] [@jblow-stream-2019-01-29-compiler-progress-report-demo, 0:54:38] [@jblow-stream-2020-12-04-programming-oceananigans-8, 1:15:13]

```jai
Draw_Emitter_Mode :: enum {
    ABOVE_WATER;
    BELOW_WATER;
    OFFSCREEN;
}
```

### Underlying type

An underlying integer type may be written right after the `enum` keyword, as in `enum u8`. An enum's size and type are not determined by its members. An enum declared with a specific size checks whether each member value fits in that many bits. The following declaration sets the underlying type to `u8` and gives two members explicit values. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 4:36:08] [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js-l9xuwmbffim, 0:24:41] [@jblow-2017-10-04-compiler-debugging, 0:48:13] [@nuno-afonso-2020-01-10-joy-programming-jai-part-4-flow, 0:02:08] [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0, 2:32:35]

```jai
Invader_Action :: enum u8 {
    FALLING_IN :: 0;
    POST_SPLINING :: 2;
}
```

### Member values

A member may be given an explicit integer value with `::`, and the integer can be hexadecimal, as in `0x2000`. Only integers may serve as member values, and a `u8`-typed expression is refused. A member may refer to an earlier member, while a reference to a later member may create a circular dependency. Inserting a member in the middle of an enum can change the implicit numbers that follow it, and this affects data that is serialized with those numbers. A final member called `NUM_VALUES` can be declared, giving the count of the enum's values. [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0, 2:58:56] [@jblow-2018-01-07-bug-fix-program-print-work, 0:38:18] [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 2:17:09] [@jblow-stream-2019-01-29-compiler-debugging-maybe-optimization-1, 0:05:10] [@jblow-2018-09-23-game-engine-programming-particle-system-features, 1:25:11] [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 3:07:38]

## Flag enums

### Flag declaration

An enum declared with `enum_flags` is a flags enum, and its members can be joined with the bitwise OR operator. The keyword may be followed by an underlying integer type, as in `enum_flags u16`, and members are assigned with `::` in the same way as in an enum. Members may be given hexadecimal values, and a member may omit its value. The following declaration defines `All` as the bitwise OR of five members. [@jblow-stream-2022-03-13-ui-situation-uzs406dpshe, 2:53:48] [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0, 2:58:56] [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 5:28:50] [@jblow-stream-2026-06-25-delivering-value-people, 1:54:20] [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 0:05:09] [@jblow-stream-2022-03-16-packaging-situation-plus-tea, 0:51:44]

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

### Automatic values

When values are assigned automatically in an `enum_flags` declaration, each value is double the one before, so the values are powers of two. The compiler reports an error when automatic assignment follows a value that is not a single flag. Zero converts implicitly to every enum type, whereas other integers need an explicit cast to the flags type. [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:03:26] [@jblow-stream-2019-01-29-compiler-progress-report-demo, 0:41:52] [@jblow-stream-2019-01-29-compiler-progress-report-demo, 0:44:56] [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:07:16]

### Printing and tests

Declaring an enum as flags changes how its values are printed. A flags value is printed as the set flags' names separated by `|`. Testing a flags value yields `true` or `false`, so it works as a boolean. [@jblow-stream-2022-03-20-animation-file-format, 2:21:55] [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 0:08:10] [@jblow-stream-2020-01-08-thanksmorning-game-programming-movement-stuff, 1:47:37]

## Anonymous enums

An enumeration may be defined for a single variable without a name. Members of an anonymous enum declared inside a struct are visible within that struct's scope. Values of an anonymous enum enter the local scope with no `using` statement needed. An anonymous enum type may be constructed and handed over by value in type-argument position. [@tsoding-daily-2022-09-19-no-engine-gamedev-how-i-design, 0:14:22] [@jblow-stream-2019-01-29-compiler-bug-fixin, 1:31:36] [@jblow-stream-2019-01-29-compiler-bug-fixin, 1:33:42] [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:14:57] [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:17:18]

## Member access

### Member references

A member is written with a dot in front of its name, as in `.OFFSCREEN`. When the context makes the enum member clear, the enum type name may be omitted. Enum values are namespaced automatically, so they need no prefix. The body of an enum forms a scope in which every declaration is a constant of that enum type. [@jblow-stream-2021-03-29-compiler-thread-stuff, 1:43:08] [@jblow-stream-2020-12-04-programming-oceananigans-8, 1:15:34] [@jblow-stream-2025-02-07-drilling-holes-ocean, 1:15:53] [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 2:09:11] [@jblow-2023-05-09-improving-invaders, 1:00:20]

### Unary dot

A unary dot before an enum identifier selects that enum value when the context fixes the enum type. The same form assigns an enum value without a type name. A comparison between an enum value and a specific enum type makes the compiler deduce the enum type of the value, provided the value belongs to that enum. If the enum type can be queried, a leading dot is enough to name the value. The following condition compares `x` with `.INTEGER`. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:10:46] [@reddit-2025-05-19-why-dont-jai-users-share-their-mt38mp3] [@jblow-stream-2023-08-08-compiler, 0:48:10] [@jblow-stream-2021-03-22-compiler-fixins, 0:41:03] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 2:09:02]

```jai
if x == .INTEGER then { ... }
```

### Bare member names

Where the context fixes the enum type, a member can also be written without the dot. A bare name is a member only when nothing in scope has that name: a local, parameter, global, constant or import of the same spelling keeps its meaning. It works wherever `.NAME` does with a known enum type, including flag enums:

```jai
Cursor :: enum { ARROW; IBEAM; WAIT; }
Access :: enum_flags { READ; WRITE; }

set :: (c: Cursor, a: Access = READ) { }

main :: () {
    c: Cursor = ARROW;             // the declaration's type is `Cursor`
    set(IBEAM, READ | WRITE);      // arguments, defaults, overloads
    if c == WAIT { }               // comparisons and `case` labels
    cursors := Cursor.[ARROW, IBEAM];

    ARROW := Cursor.WAIT;          // from here `ARROW` is this variable
}
```

A name that is a member of no enum the context allows stays an unknown identifier. When it is a member of another enum in scope, the error says which one.

### Array indices

An enum value can index an array when its enum type is written fully qualified. The leading-dot form cannot be used as an array index. When the subscript type is an integer, a unary-dot value used as a subscript cannot be resolved, because the enum type is unknown. [@jblow-stream-2024-11-06-compiler-q-september-2024, 2:33:21] [@jblow-stream-2024-11-06-compiler-q-september-2024, 2:33:26] [@jblow-stream-2021-03-22-compiler-fixins, 0:41:10]

## Types and conversions

### Strictness

The representational type of an enum is its loose type, and enum values can be cast to it. A named enum is a strict type; it never converts to another type. Assigning the integer `10` to such an enum is a compile-time type mismatch error. The compiler can detect when one enum's value is used where a different enum is expected. The members of an unnamed enum are loosely typed integers, which lets the compiler infer a type for them when they are stored elsewhere. [@jblow-2014-10-31-demo-base-language-compile-time-execution, 0:17:24] [@jblow-2014-12-11-demo-iteration-arrays-uninitialized-values-enums, 0:48:42] [@jblow-2017-01-28-livestream-application-programming-menu, 2:13:15] [@jblow-2014-10-31-demo-base-language-compile-time-execution, 0:17:10] [@jblow-2014-12-11-demo-iteration-arrays-uninitialized-values-enums, 0:49:03]

### Arithmetic and bool

With autocast, an integer added to an enum value yields the enum value it corresponds to. Without autocast, adding an integer to an enum is normally an error. Enum values do not currently convert to `bool`. [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:02:05] [@jblow-stream-2019-01-29-compiler-progress-report-demo, 0:40:18] [@jblow-2017-02-06-game-engine-programming-drop-down-console, 0:14:07]

## Iteration

The `enum values` form walks over an enumeration's values. An enum may also be iterated over to obtain its numerical values. An array that can be referenced is defined by the enum, so its member names can be printed. [@tsoding-daily-2026-11-05-immediate-mode-shortcuts-system, 0:27:51] [@steven-mccauley-2026-11-25-learning-jai-programming-episode-9, 0:38:00] [@jblow-2015-03-10-arguments-return-values, 0:04:48]

## Switch

Setting the `switch enum` flag causes unhandled enum cases to be reported. The report still happens when the switch includes a `default` branch. [@tsoding-daily-2023-08-13-new-library-matching-patterns, 1:02:01]

## Errors

### Ranges

A numeric value that exceeds the capacity of the enum's integer type is reported as an error. Zero is treated as in range by every enum value range check. [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js-l9xuwmbffim, 1:20:38] [@jblow-stream-2020-07-23-programming-compiler-bug-hunt, 0:49:14] [@valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part, 1:12:34]

### Invalid values and names

Referring to a member that the enum does not declare is reported as an error. An enum-typed value may hold a number that is not one of its declared members. A value of an enum type that is passed to code can fall outside the declared members. [@jblow-stream-2023-08-08-compiler, 0:48:10] [@jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals, 0:53:31] [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 1:49:38]

### Restrictions

Inside an enum body, `if` statements are allowed, whereas macros are not. Enums nested inside another enum are treated as ill-defined, so the enum parser does not handle them. Members appended to an enum once dependent code is already compiling may produce undecidable results. Enums are not supported as tag unions. [@jblow-stream-2021-03-21-compiler-programming, 1:48:27] [@jblow-2014-11-12-namespaces-using-part-1, 0:47:05] [@jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals, 0:50:04] [@jblow-stream-2025-03-05-finishing-reading-this-long-article-then, 2:50:13]
