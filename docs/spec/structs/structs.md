# Structs

Struct declarations, members, nesting, pointers to structs and comparison.

## Declaration

A struct type is introduced by a name, then `::`, then the keyword `struct`, followed by a braced body that holds the members. Structs take compile-time arguments. A semicolon after a struct declaration is accepted and has no effect. The word `struct` cannot serve as a variable name.[1][2][3][4][5][6]

A struct declared in a procedure body is checked even when nothing uses it.

## Members

Each member is written as a name, a colon, a type, and a semicolon. Several members of one type can be declared in a single declaration by separating their names with commas. The following struct has one member, `slides`, whose type is an array of pointers to `Slide`.[7][8]

```jai
Slideshow :: struct {
    slides: [] *Slide;
}
```

A struct has no private or protected members. Structs hold data and have no methods. A procedure declared in a struct body is a constant in the struct's scope: it is called as `Counter.double(4)`, takes no storage in an instance and gets no implicit `this`. Jai has no class construct separate from structs.[9][10][11]

## Pointers to structs

A member may have a pointer type, which is written with `*` before the type name. Applying a dereference to a pointer to a struct gives the struct value that the pointer refers to.[7][12]

## Nested and recursive structs

A struct may hold other structs as members, and one of its fields can be a pointer that points at the struct's own type. A struct cannot contain itself by value, because such a struct would have infinite size, so value recursion is not supported. A struct also cannot be declared inside itself, so an anonymous struct member that holds the outer type by value is rejected too.[13][14][15][16]

## Default values and initializers

A member may be declared with an inferred initializer, using `:=` in place of a type. A struct may also give its members default values. Running a struct's initializer also initializes the structs nested within it. The following line declares a member with an inferred initializer whose value is `-1.0`.[17][18][19][20]

```jai
sleep_countdown := -1.0;
```

## Struct values

A struct value can be declared with a struct name as its type. A struct value may be built with a literal that starts with a dot and lists values by position, which sets the struct's members from those values. The following literal supplies two positional values, the first of which is a call expression.[21][22]

```jai
.{lerp(line.x0, line.x1, t), line.y}
```

## Struct types and identity

Each struct declaration introduces a distinct struct type of its own, so two declarations with the same members are different types. Two struct types with the same name and members, declared in different modules, are also different types. Two struct types are compatible only if they are one and the same type. Struct descriptions written separately are not the same type by default, even if they look alike.[23][24][25]

## Anonymous structs

A struct type can be written with no name attached, and a variable can take such a type directly. A generated struct can be given a type through type inference even when that type cannot be named in the source. A struct is a first-class value, and it may exist unattached to any declaration.[26][27][28][29][30]

The names of an anonymous struct placed in another scope become visible in that scope through `using`. A variable declared inside an anonymous struct belongs to that struct, and its name is linked into the enclosing struct. A struct converts implicitly to the anonymous member it holds.[31][32][33]

## Struct scope and body

Declaring a struct sets up a scope. The struct itself stands for data that may come to exist, not for data already present in the program. A name declared at the top level can be used inside a struct declaration as if it were declared there. Because struct bodies have no fixed order, members may refer to one another freely.[34][35][36]

## Statements in a struct body

Statements in a struct body may assign to members without declaring anything. A `static if` is also accepted as a statement in a struct scope. An `assert` may appear inside a struct. Within a struct declaration, an `#if` branch decides which members are added or removed. It is an error when an assignment inside a struct declaration refers to a variable, because the value must be constant.[37][38][39][40] A statement that only runs, such as an `if`, a loop, a block or a `defer`, is an error in a struct body; `#if` chooses members at compile time.

## Modifying structs

Adding members to a struct that already exists is not permitted: declaring the same name again is an error. At present, a metaprogram is unable to alter what a struct body contains.[41][42]

## Empty structs

Empty struct declarations are allowed. An empty struct reference can be neither dereferenced nor used to produce an address.[43][44]

## Non-instantiable structs

A struct that cannot be instantiated, such as a polymorphic struct named without its arguments, is rejected when a variable of it is declared.[45][46]

## Comparison

Applying `==` to a struct or to an array is reported as an error by the compiler, so equality comparison with `==` is not supported for structs or arrays at present.[47][48] A struct with an `operator ==` compares through that operator.

## Type information

A struct's type information also lists its constant members, flagged `.CONSTANT`. The `type info struct` form lists a struct's members with their names and types. The type information structures stand for every type a program can express, and no new types can be made while the program runs. Unless it is stored in its own data, a struct carries no type information.[49][50][51][52]

[1]: @cakez-2024-01-05-i-made-terraria-jai-programming-language 0:02:41
[2]: @jblow-stream-2026-06-25-delivering-value-people 1:16:20
[3]: @jblow-2018-01-06-q-enum-flags-unions-anonymous-structs 0:10:43
[4]: @jblow-stream-2019-01-29-late-night-pro-gramming 0:16:17
[5]: @jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i 0:06:06
[6]: @jblow-stream-2021-06-07-editing-text-files-2 0:51:49
[7]: @jblow-2017-08-04-slideshow-program-part-2-input-handling 0:03:17
[8]: @jblow-2023-05-15-treemap-viewer-part-3 3:33:00
[9]: @nuno-afonso-2020-01-10-joy-programming-jai-part-6-complex 0:04:07
[10]: @the-audio-programmer-2023-03-01-chowdsp-coding-livestream-5-plugin-development 0:08:38
[11]: @jblow-2018-02-12-game-engine-programming-editor-ui-work 1:51:08
[12]: @episode-7-unions-2026-11-24-learning-jai-programming 0:07:01
[13]: @jblow-stream-2020-06-22-compiler-lets-documenting 1:28:21
[14]: @steven-mccauley-2026-11-23-learning-jai-programming-episode-6 0:58:23
[15]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 1:22:37
[16]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings 2:25:07
[17]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0 2:31:59
[18]: @jblow-stream-2020-06-22-compiler-lets-documenting 1:28:24
[19]: @jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont 2:14:16
[20]: @jblow-stream-2019-01-29-demo-constructors-destructors 1:11:55
[21]: @jblow-2014-12-11-demo-iteration-arrays-uninitialized-values-enums 0:12:49
[22]: @jblow-2023-05-09-improving-invaders 2:34:57
[23]: @jblow-stream-2021-11-22-if-jackass 1:30:22
[24]: @jblow-stream-2021-03-21-morning-compiler-programming 0:33:12
[25]: @jblow-stream-2021-07-21-discussion-about-notes 1:50:02
[26]: @jblow-stream-2019-01-29-compiler-progress-report-demo 0:54:03
[27]: @jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs 0:15:39
[28]: @jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs 0:23:48
[29]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line 0:17:07
[30]: @jblow-stream-2021-07-21-discussion-about-notes 0:48:40
[31]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings-wmj36y8yuk 0:05:35
[32]: @wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks 2:10:55
[33]: @jblow-2015-01-21-data-oriented-demo-soa-composition 0:33:19
[34]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 2:11:51
[35]: @jblow-2023-01-29-programming-language-q-january-2023 0:16:25
[36]: @jblow-stream-2019-01-29-compiler-bug-fixin-5b0q3yi2jzy 1:18:44
[37]: @jblow-2018-01-13-constexpr-fix-assert-fix-if-fix 1:05:32
[38]: @jblow-stream-2019-01-29-compiler-programming-6 1:30:40
[39]: @hn-2023-09-03-focus-simple-fast-text-editor-written-37368898
[40]: @jblow-stream-2019-01-29-night-time-compiler-crash-fixes 0:19:07
[41]: @jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff 1:40:27
[42]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 8:32:24
[43]: @tsoding-daily-2025-02-14-what-if-web-was-just-simplier 1:15:47
[44]: @jblow-stream-2021-07-02-making-thing 1:54:54
[45]: @jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i 1:34:41
[46]: @jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i 1:43:56
[47]: @jblow-stream-2021-11-13-late-night-compiler-fixprovements 1:45:39
[48]: @jblow-stream-2021-03-21-morning-compiler-programming 2:59:44
[49]: @jblow-stream-2020-06-22-metaprogramming-soa-stuff 2:20:31
[50]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 2:25:56
[51]: @jblow-2017-07-23-q-implicit-polymorphism-stronger-type-info 0:06:53
[52]: @reddit-2020-05-08-compiler-lets-documenting-fpwit8r
