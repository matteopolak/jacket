# Struct members and access

Members, fields, member access and dereferencing struct pointers.

## Declaration

A member declaration gives the member's name, then a colon, then its type. The line below declares a member named `position` of type `Vector2`.[1]

```jai
position: Vector2
```

A struct may hold members whose types are other structs, and no `using` is needed for this.[2]

## Default values

A struct member, or field, may have a default value, given with `:=` in its declaration. The line below gives the member `first_move` the default value `true`.[3][4][5]

```jai
first_move := true;
```

A struct body may also contain assignments to members. Such an assignment overrides the member's default value.[6][7]

## Constant members

A constant member belongs to the struct type, so instances hold no copy of it. A struct whose members are all constants is allowed. Reading a non-constant member through the struct's name, without an instance, is an error; `type_of(Piece.rank)` is allowed because it asks only for the member's type.[8][9][10][11] `size_of(Piece.rank)` reads the member and is an error; write `size_of(type_of(Piece.rank))`.

## Memory layout

Members are laid out in memory in the order they are declared, so removing even an unused member can break code that depends on the layout. A deprecated member still takes up space.[12][13][14]

A member of size zero, such as one of type `void` or a `[0]` array, occupies no bytes. `#overlay(name)` before a member makes it start at the same offset as the member `name`, so the two share storage; the older `#place` directive is deprecated. The line below overlays `mi` on `whole`.[15][16]

```jai
#overlay(whole) mi: u16;
```

## Member access

The dot operator reaches the members of a struct, directly or through a pointer to it, which is dereferenced automatically. `s.a[b]` subscripts the member `a` of `s`. A struct's type information lists its members, which can be iterated over. Accessing a member that the type does not have is an error.[17][18][19][20][21][22]

## Pointers to structs

A pointer member may point to a struct that is declared later, so two structs can point to each other. Code that reaches through such a pointer is compiled once the definition of the struct is resolved.[23][24][25]

## Using

`using` on a struct member lets that member's members be referred to alongside those of the enclosing struct. Jai has no private struct members. A `using` that brings in a name that is already in use is a compile-time error. At top level, `using p: P;` makes the members of `p` usable by name in procedures.[26][27][28][29]

[1]: @andreherman-2026-11-29-space-invaders-from-scratch-jai-part 0:16:00
[2]: @jblow-stream-2019-01-29-compiler-programming-trying-ask-where-visual 1:32:03
[3]: @jblow-stream-2020-06-22-compiler-pro-gramming-fixing-problems 3:54:48
[4]: @jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont 0:50:04
[5]: @jblow-stream-2020-12-04-programming-oceananigans-8 1:16:29
[6]: @jblow-stream-2019-01-29-compiler-programming-6 1:09:26
[7]: @jblow-stream-2019-09-04-compiler-big-structural-changes 0:24:01
[8]: @jblow-stream-2019-09-04-learning-adts-clojure-transpiled-wasm-aws 1:41:25
[9]: @jblow-2016-03-17-demo-structs-parameters 0:53:11
[10]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1 0:53:54
[11]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 2:17:11
[12]: @jblow-stream-2019-09-04-compiler-restructuration 0:15:03
[13]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 8:40:08
[14]: @jblow-stream-2019-09-04-game-development-do-list-infinity-minus-yzdqge3bg08 2:28:01
[15]: @x-2026-08-13-2087703915341176917
[16]: @valigo-2025-01-18-jai-game-tools-programming-windows-edition 5:28:37
[17]: @the-audio-programmer-2023-04-17-chowdsp-coding-livestream-9-jai-real 1:23:26
[18]: @jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt 0:22:06
[19]: @jblow-2024-01-26-discussion-casey-muratori-about-how-easy 0:55:35
[20]: @x-2019-11-04-1191276319297830913
[21]: @jblow-stream-2021-08-26-juicing-2 4:07:58
[22]: @jblow-2023-05-15-treemap-viewer-part-3 0:01:41
[23]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 0:37:46
[24]: @jblow-2017-02-04-livestream-compiler-debugging 0:22:06
[25]: @jblow-2017-06-05-q-temporary-storage-expandable-context 0:11:20
[26]: @jblow-stream-2023-01-31-double-tap-ez-clap 1:54:05
[27]: @jblow-stream-2023-01-31-double-tap-ez-clap 1:57:23
[28]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks 0:21:54
[29]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 3:13:30
