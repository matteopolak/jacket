# Enums

Enum declarations, values and flags.

## Declaration

### Form and members

An enum takes the form of a name, `::`, the keyword `enum`, and a braced list of members. Each member ends with a semicolon, and members are written with the syntax of constant declarations. A member without an explicit value is numbered from the value of the preceding member, and the first member of an enum with no assigned values is zero. An enum variable with no initial value is zero, whether or not a member has that value. The following declaration has three members without explicit values, so they take the values 0, 1 and 2.[1][2][3][4][5][6]

```jai
Draw_Emitter_Mode :: enum {
    ABOVE_WATER;
    BELOW_WATER;
    OFFSCREEN;
}
```

### Underlying type

An underlying integer type may be written right after the `enum` keyword, as in `enum u8`. An enum's size and type are not determined by its members. An enum declared with a specific size checks whether each member value fits in that many bits. The following declaration sets the underlying type to `u8` and gives two members explicit values.[7][8][9][10][11]

```jai
Invader_Action :: enum u8 {
    FALLING_IN :: 0;
    POST_SPLINING :: 2;
}
```

### Member values

A member may be given an explicit integer value with `::`, which can be written in hexadecimal, as in `0x2000`. A value must be an integer constant. A member may refer to an earlier member, while a reference to a later member may create a circular dependency. Inserting a member in the middle of an enum can change the implicit numbers that follow it, which matters for data serialized with those numbers.[12][13][14][15][16]

## Flag enums

### Flag declaration

An enum declared with `enum_flags` is a flags enum, and its members can be joined with the bitwise OR operator. The keyword may be followed by an underlying integer type, as in `enum_flags u16`, and members are assigned with `::` in the same way as in an enum. Members may be given hexadecimal values, and a member may omit its value. The following declaration defines `All` as the bitwise OR of five members.[17][12][18][19][20][21]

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

When values are assigned automatically in an `enum_flags` declaration, each value is double the one before, so the values are powers of two. The compiler reports an error when automatic assignment follows a value that is not a single flag. An integer constant converts implicitly to every enum type, whereas an integer variable needs an explicit cast.[22][23][24][25]

### Printing and tests

Declaring an enum as flags changes how its values are printed. A flags value is printed as the set flags' names separated by `|`. Testing a flags value yields `true` or `false`, so it works as a boolean.[26][27][28]

## Anonymous enums

An enum type may be written without a name, for a single variable or member. The members of an anonymous enum declared inside a struct or a procedure can be used by their bare names there, without `using`.[29][30][31][32]

## Member access

### Member references

A member is written with a dot in front of its name, as in `.OFFSCREEN`, when the context fixes the enum type; otherwise it is written with the type, as in `Draw_Emitter_Mode.OFFSCREEN`. The body of an enum is a scope in which every declaration is a constant of the enum type.[33][34][35][36][37]

### Unary dot

The context can fix the type through a declaration, an assignment or a comparison with a value of the enum, as in the condition below.[38][39][40][41][42]

```jai
if x == .INTEGER { }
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

An enum value can index an array when written with its type, as in `a[Draw_Emitter_Mode.OFFSCREEN]`. A leading dot does not work there, because an array index does not tell the compiler which enum is meant.[43][44][45]

## Types and conversions

### Strictness

An enum has an underlying integer type, and its values can be cast to it. A named enum is a strict type that never converts implicitly to another type. Assigning an integer variable to it is a type mismatch, while an integer constant such as `10` converts. Using one enum's value where another enum is expected is an error. The values of an unnamed enum are typed loosely enough to be stored in other integer places.[46][47][48][49][50]

### Arithmetic and bool

An integer constant added to or subtracted from an enum value gives a value of the enum. An enum value does not convert to `bool` when it is assigned or passed. It can still be a condition, where it is true when its value is not zero, so `if E.B` holds for a member other than zero.[51][52][53]

## Iteration

`enum_values_as_s64(E)` gives the values of the enum `E`, and `enum_names(E)` gives the member names, so both can be iterated over and printed.[54][55][56]

## Complete matches

Jai has no `switch` statement; a value is matched with `if x == { case ...; }`. Writing `if #complete x == {` makes the compiler report any member that has no `case`.[57]

## Errors

### Ranges

A member value that does not fit the enum's integer type is an error. Zero is in range for every enum.[58][59][60]

### Invalid values and names

Referring to a member that the enum does not declare is reported as an error. An enum-typed value may hold a number that is not one of its declared members. A value of an enum type that is passed to code can fall outside the declared members.[40][61][62]

### Restrictions

An enum body may contain a `#if`. An enum cannot be declared inside another enum. Enums are not tagged unions; see [unions](unions.md).[63][64][65][66]

[1]: @cakez-2024-01-05-i-made-terraria-jai-programming-language 0:02:30
[2]: @jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs 0:01:22
[3]: @jblow-2018-01-07-compiler-debugging 0:02:00
[4]: @episode-7-unions-2026-11-24-learning-jai-programming 0:30:17
[5]: @jblow-stream-2019-01-29-compiler-progress-report-demo 0:54:38
[6]: @jblow-stream-2020-12-04-programming-oceananigans-8 1:15:13
[7]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 4:36:08
[8]: @jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js-l9xuwmbffim 0:24:41
[9]: @jblow-2017-10-04-compiler-debugging 0:48:13
[10]: @nuno-afonso-2020-01-10-joy-programming-jai-part-4-flow 0:02:08
[11]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0 2:32:35
[12]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0 2:58:56
[13]: @jblow-2018-01-07-bug-fix-program-print-work 0:38:18
[14]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 2:17:09
[15]: @jblow-stream-2019-01-29-compiler-debugging-maybe-optimization-1 0:05:10
[16]: @jblow-2018-09-23-game-engine-programming-particle-system-features 1:25:11
[17]: @jblow-stream-2022-03-13-ui-situation-uzs406dpshe 2:53:48
[18]: @valigo-2025-01-18-jai-game-tools-programming-windows-edition 5:28:50
[19]: @jblow-stream-2026-06-25-delivering-value-people 1:54:20
[20]: @jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy 0:05:09
[21]: @jblow-stream-2022-03-16-packaging-situation-plus-tea 0:51:44
[22]: @jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs 0:03:26
[23]: @jblow-stream-2019-01-29-compiler-progress-report-demo 0:41:52
[24]: @jblow-stream-2019-01-29-compiler-progress-report-demo 0:44:56
[25]: @jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs 0:07:16
[26]: @jblow-stream-2022-03-20-animation-file-format 2:21:55
[27]: @jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy 0:08:10
[28]: @jblow-stream-2020-01-08-thanksmorning-game-programming-movement-stuff 1:47:37
[29]: @tsoding-daily-2022-09-19-no-engine-gamedev-how-i-design 0:14:22
[30]: @jblow-stream-2019-01-29-compiler-bug-fixin 1:31:36
[31]: @jblow-stream-2019-01-29-compiler-bug-fixin 1:33:42
[32]: @jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs 0:14:57
[33]: @jblow-stream-2021-03-29-compiler-thread-stuff 1:43:08
[34]: @jblow-stream-2020-12-04-programming-oceananigans-8 1:15:34
[35]: @jblow-stream-2025-02-07-drilling-holes-ocean 1:15:53
[36]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 2:09:11
[37]: @jblow-2023-05-09-improving-invaders 1:00:20
[38]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 1:10:46
[39]: @reddit-2025-05-19-why-dont-jai-users-share-their-mt38mp3
[40]: @jblow-stream-2023-08-08-compiler 0:48:10
[41]: @jblow-stream-2021-03-22-compiler-fixins 0:41:03
[42]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 2:09:02
[43]: @jblow-stream-2024-11-06-compiler-q-september-2024 2:33:21
[44]: @jblow-stream-2024-11-06-compiler-q-september-2024 2:33:26
[45]: @jblow-stream-2021-03-22-compiler-fixins 0:41:10
[46]: @jblow-2014-10-31-demo-base-language-compile-time-execution 0:17:24
[47]: @jblow-2014-12-11-demo-iteration-arrays-uninitialized-values-enums 0:48:42
[48]: @jblow-2017-01-28-livestream-application-programming-menu 2:13:15
[49]: @jblow-2014-10-31-demo-base-language-compile-time-execution 0:17:10
[50]: @jblow-2014-12-11-demo-iteration-arrays-uninitialized-values-enums 0:49:03
[51]: @jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs 0:02:05
[52]: @jblow-stream-2019-01-29-compiler-progress-report-demo 0:40:18
[53]: @jblow-2017-02-06-game-engine-programming-drop-down-console 0:14:07
[54]: @tsoding-daily-2026-11-05-immediate-mode-shortcuts-system 0:27:51
[55]: @steven-mccauley-2026-11-25-learning-jai-programming-episode-9 0:38:00
[56]: @jblow-2015-03-10-arguments-return-values 0:04:48
[57]: @tsoding-daily-2023-08-13-new-library-matching-patterns 1:02:01
[58]: @jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js-l9xuwmbffim 1:20:38
[59]: @jblow-stream-2020-07-23-programming-compiler-bug-hunt 0:49:14
[60]: @valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part 1:12:34
[61]: @jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals 0:53:31
[62]: @jblow-stream-2019-01-29-game-engine-programming-sound-system 1:49:38
[63]: @jblow-stream-2021-03-21-compiler-programming 1:48:27
[64]: @jblow-2014-11-12-namespaces-using-part-1 0:47:05
[65]: @jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals 0:50:04
[66]: @jblow-stream-2025-03-05-finishing-reading-this-long-article-then 2:50:13
