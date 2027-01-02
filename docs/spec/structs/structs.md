# Structs

A struct is a type that groups named members, laid out in memory in the order they are declared.

## Declaration

A struct type is declared with a name, `::`, the keyword `struct` and a body in braces that holds the members. A struct can take compile-time arguments, and a semicolon after the declaration is accepted and has no effect. Because `struct` is a keyword, it cannot name a variable.[1][2][3][4][5][6]

A struct declared in a procedure body is checked even when nothing uses it.

## Members

Each member is written as a name, a colon, a type and a semicolon, and several members of one type can share a declaration by separating their names with commas.[7][8][9] This struct has one member, `slides`, whose type is an array of pointers to `Slide`.[7][8]

```jai
Slideshow :: struct {
    slides: [] *Slide;
}
```

A struct may hold members whose types are other structs, and no `using` is needed for this.[10]

A struct has no private or protected members, and no methods. A procedure declared in a struct body is a constant in the struct's scope: it is called as `Counter.double(4)`, takes no storage in an instance and gets no implicit `this`. Jai has no classes.[11][12][13]

## Default values and initializers

A member can be declared with `:=` and a value in place of a type; its type is inferred and the value is its default. Initializing a struct also initializes the structs inside it.[14][15][16][17][18][19][20]

```jai
sleep_countdown := -1.0;
first_move := true;
```

A struct body may also contain assignments to members, and such an assignment overrides the member's default value.[21][22]

## Constant members

A constant member belongs to the struct type, so instances hold no copy of it, and a struct whose members are all constants is allowed. Reading a non-constant member through the struct's name, without an instance, is an error; `type_of(Piece.rank)` is allowed because it asks only for the member's type.[23][24][25][26] `size_of(Piece.rank)` reads the member and is an error; write `size_of(type_of(Piece.rank))`.

## Memory layout

Members are laid out in memory in the order they are declared, so removing even an unused member can break code that depends on the layout. A deprecated member still takes up space.[27][28][29]

A member of size zero, such as one of type `void` or a `[0]` array, occupies no bytes. `#overlay(name)` before a member makes it start at the same offset as the member `name`, so the two share storage; the older `#place` directive is deprecated.[30][31]

```jai
#overlay(whole) mi: u16;
```

[Struct layout](struct-layout.md) covers alignment, padding and size.

## Member access

The dot operator reaches the members of a struct, directly or through a pointer to it, which is dereferenced automatically, so `s.a[b]` subscripts the member `a` of `s`. A struct's type information lists its members, which can be iterated over. Accessing a member that the type does not have is an error.[32][33][34][35][36][37]

## Pointers to structs

A member may have a pointer type, written with `*` before the type name, and dereferencing a pointer to a struct gives the struct value.[7][38]

A pointer member may point to a struct that is declared later, so two structs can point to each other. Code that reaches through such a pointer is compiled once the definition of the struct is resolved.[39][40][41]

## Nested and recursive structs

A struct may hold other structs as members, and one of its fields can be a pointer at the struct's own type. A struct cannot contain itself by value, because it would have infinite size. It also cannot be declared inside itself, so an anonymous struct member that holds the outer type by value is rejected too.[42][43][44][45]

## Using

`using` on a struct member lets that member's members be referred to alongside those of the enclosing struct. Jai has no private struct members, and a `using` that brings in a name that is already in use is a compile-time error. At top level, `using p: P;` makes the members of `p` usable by name in procedures.[46][47][48][49]

## Struct values

A struct variable is declared with the struct's name as its type. A struct value can be built with a literal that starts with a dot and lists values in member order, here two of them, the first a call.[50][51]

```jai
.{lerp(line.x0, line.x1, t), line.y}
```

## Struct types and identity

Each struct declaration introduces a distinct struct type, so two declarations with the same members are different types, even if they look alike. Two struct types with the same name and members declared in different modules are different too, and two struct types are compatible only if they are one and the same type.[52][53][54]

## Anonymous structs

A struct type can be written without a name, and a variable can have such a type directly. Code can declare a value of a type that it cannot name, by type inference, and a struct type is a value like any other type.[55][56][57][58][59]

The members of an anonymous struct member become visible in the enclosing struct through `using`, and the enclosing struct converts implicitly to it.[60][61][62]

## Struct scope and body

A struct declaration makes a scope; it describes data without creating any. Names declared at top level can be used inside it, and a struct body has no fixed order, so members can refer to one another freely.[63][64][65]

## Statements in a struct body

A struct body may assign to members, and may contain `#assert` and `#if`, which chooses the members that exist. The values in such assignments must be constant, so referring to a variable is an error.[66][67][68][69] A statement that only runs, such as an `if`, a loop, a block or a `defer`, is an error in a struct body.

## Modifying structs

Members cannot be added to a struct after its declaration: declaring the same name again is an error. A metaprogram cannot currently change what a struct body contains.[70][71]

## Empty structs

Empty struct declarations are allowed.[72]

## Non-instantiable structs

A struct that cannot be instantiated, such as a polymorphic struct named without its arguments, is rejected where a variable of it is declared.[73][74]

## Comparison

The compiler reports an error for `==` applied to a struct or to an array, so `==` does not currently compare either.[75][76] A struct with an `operator ==` compares through that operator.

## Type information

A struct's type information, `Type_Info_Struct`, lists its members with their names and types, including constants, which are flagged `.CONSTANT`. A struct value itself carries no type information.[77][78][79]

[1]: @cakez-2024-01-05-i-made-terraria-jai-programming-language 0:02:41
[2]: @jblow-stream-2026-06-25-delivering-value-people 1:16:20
[3]: @jblow-2018-01-06-q-enum-flags-unions-anonymous-structs 0:10:43
[4]: @jblow-stream-2019-01-29-late-night-pro-gramming 0:16:17
[5]: @jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i 0:06:06
[6]: @jblow-stream-2021-06-07-editing-text-files-2 0:51:49
[7]: @jblow-2017-08-04-slideshow-program-part-2-input-handling 0:03:17
[8]: @jblow-2023-05-15-treemap-viewer-part-3 3:33:00
[9]: @andreherman-2026-11-29-space-invaders-from-scratch-jai-part 0:16:00
[10]: @jblow-stream-2019-01-29-compiler-programming-trying-ask-where-visual 1:32:03
[11]: @nuno-afonso-2020-01-10-joy-programming-jai-part-6-complex 0:04:07
[12]: @the-audio-programmer-2023-03-01-chowdsp-coding-livestream-5-plugin-development 0:08:38
[13]: @jblow-2018-02-12-game-engine-programming-editor-ui-work 1:51:08
[14]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0 2:31:59
[15]: @jblow-stream-2020-06-22-compiler-lets-documenting 1:28:24
[16]: @jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont 2:14:16
[17]: @jblow-stream-2019-01-29-demo-constructors-destructors 1:11:55
[18]: @jblow-stream-2020-06-22-compiler-pro-gramming-fixing-problems 3:54:48
[19]: @jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont 0:50:04
[20]: @jblow-stream-2020-12-04-programming-oceananigans-8 1:16:29
[21]: @jblow-stream-2019-01-29-compiler-programming-6 1:09:26
[22]: @jblow-stream-2019-09-04-compiler-big-structural-changes 0:24:01
[23]: @jblow-stream-2019-09-04-learning-adts-clojure-transpiled-wasm-aws 1:41:25
[24]: @jblow-2016-03-17-demo-structs-parameters 0:53:11
[25]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1 0:53:54
[26]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 2:17:11
[27]: @jblow-stream-2019-09-04-compiler-restructuration 0:15:03
[28]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 8:40:08
[29]: @jblow-stream-2019-09-04-game-development-do-list-infinity-minus-yzdqge3bg08 2:28:01
[30]: @x-2026-08-13-2087703915341176917
[31]: @valigo-2025-01-18-jai-game-tools-programming-windows-edition 5:28:37
[32]: @the-audio-programmer-2023-04-17-chowdsp-coding-livestream-9-jai-real 1:23:26
[33]: @jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt 0:22:06
[34]: @jblow-2024-01-26-discussion-casey-muratori-about-how-easy 0:55:35
[35]: @x-2019-11-04-1191276319297830913
[36]: @jblow-stream-2021-08-26-juicing-2 4:07:58
[37]: @jblow-2023-05-15-treemap-viewer-part-3 0:01:41
[38]: @episode-7-unions-2026-11-24-learning-jai-programming 0:07:01
[39]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 0:37:46
[40]: @jblow-2017-02-04-livestream-compiler-debugging 0:22:06
[41]: @jblow-2017-06-05-q-temporary-storage-expandable-context 0:11:20
[42]: @jblow-stream-2020-06-22-compiler-lets-documenting 1:28:21
[43]: @steven-mccauley-2026-11-23-learning-jai-programming-episode-6 0:58:23
[44]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 1:22:37
[45]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings 2:25:07
[46]: @jblow-stream-2023-01-31-double-tap-ez-clap 1:54:05
[47]: @jblow-stream-2023-01-31-double-tap-ez-clap 1:57:23
[48]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks 0:21:54
[49]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 3:13:30
[50]: @jblow-2014-12-11-demo-iteration-arrays-uninitialized-values-enums 0:12:49
[51]: @jblow-2023-05-09-improving-invaders 2:34:57
[52]: @jblow-stream-2021-11-22-if-jackass 1:30:22
[53]: @jblow-stream-2021-03-21-morning-compiler-programming 0:33:12
[54]: @jblow-stream-2021-07-21-discussion-about-notes 1:50:02
[55]: @jblow-stream-2019-01-29-compiler-progress-report-demo 0:54:03
[56]: @jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs 0:15:39
[57]: @jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs 0:23:48
[58]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line 0:17:07
[59]: @jblow-stream-2021-07-21-discussion-about-notes 0:48:40
[60]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings-wmj36y8yuk 0:05:35
[61]: @wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks 2:10:55
[62]: @jblow-2015-01-21-data-oriented-demo-soa-composition 0:33:19
[63]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 2:11:51
[64]: @jblow-2023-01-29-programming-language-q-january-2023 0:16:25
[65]: @jblow-stream-2019-01-29-compiler-bug-fixin-5b0q3yi2jzy 1:18:44
[66]: @jblow-2018-01-13-constexpr-fix-assert-fix-if-fix 1:05:32
[67]: @jblow-stream-2019-01-29-compiler-programming-6 1:30:40
[68]: @hn-2023-09-03-focus-simple-fast-text-editor-written-37368898
[69]: @jblow-stream-2019-01-29-night-time-compiler-crash-fixes 0:19:07
[70]: @jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff 1:40:27
[71]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 8:32:24
[72]: @tsoding-daily-2025-02-14-what-if-web-was-just-simplier 1:15:47
[73]: @jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i 1:34:41
[74]: @jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i 1:43:56
[75]: @jblow-stream-2021-11-13-late-night-compiler-fixprovements 1:45:39
[76]: @jblow-stream-2021-03-21-morning-compiler-programming 2:59:44
[77]: @jblow-stream-2020-06-22-metaprogramming-soa-stuff 2:20:31
[78]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 2:25:56
[79]: @reddit-2020-05-08-compiler-lets-documenting-fpwit8r
