# Struct layout and data layout

Layout is how a struct's members are placed in memory: their order, alignment, padding and size.

## Field order

The compiler may insert padding between members but never reorders them, so the declared order is the order in memory.[1][2][3][4][5]

## Padding and alignment

Structs are padded so that their members are aligned, following C rules, so a new member can fit into existing padding without making the struct larger. Directives control padding and alignment.[6][7][8]

A member can also sit below its type's alignment, with `#align N` on it or in a `#no_padding` struct. Reading and writing it through the struct assumes no alignment, and an `Any` or a by-value argument made from it holds an aligned copy. A pointer to it, such as `*p.d` or a view of an array member, is used like any other pointer, so on a target that faults on unaligned access, copy the value out instead of passing the pointer on. The atomic operations take such a pointer too and need it aligned: some targets fault and others lose speed or atomicity, so keep a member used atomically at its natural alignment.

## Size

The size of a struct counts the storage of every member and the padding between them, and a struct cannot be sized until the types of all its members are known.[9][10][11]

## Placement

`#overlay(a)` before a member makes it start where member `a` does, which gives a second view of the same storage.[12]

```jai
_11: float;
// ...
#overlay(_11) floats: [9] float;
```

The older `#place a` directive, written on its own before the declarations that reuse the storage from `a`, is deprecated.[13][14]

## Packing and bit fields

There are no bit fields, and members are not packed below byte granularity.[15][16]

## Struct of arrays

The language has no built-in struct-of-arrays layout; an earlier SOA/AOS feature was removed. The `Soa` module provides `Soa(T, N)` as a library type.[17][18]

## Extensions

[Struct layout extensions](../extensions/struct-layout-extensions.md): `#align` on a whole struct.

[1]: @jblow-2014-12-11-q-iteration-arrays-uninitialized-values-enums 0:18:30
[2]: @valigo-2025-10-19-test-runner-from-scratch-advanced 2:38:23
[3]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 6:26:08
[4]: @jblow-stream-2020-06-22-compiler-lets-documenting 0:24:37
[5]: @jblow-stream-2019-01-29-game-engine-programming-animation-improvements 0:30:11
[6]: @tsoding-daily-2023-06-27-do-we-even-need-garbage-collector 1:30:08
[7]: @jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long 3:05:34
[8]: @jblow-stream-2020-06-22-compiler-lets-documenting 1:31:14
[9]: @jblow-stream-2020-06-22-compiler-lets-documenting 1:29:42
[10]: @jblow-stream-2019-09-04-working-that-compiler-stuff-3 3:42:16
[11]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 3:30:51
[12]: @reddit-2023-12-07-im-porting-piece-code-that-was-kcdcdrs
[13]: @jblow-2023-05-15-treemap-viewer-part-3 3:33:05
[14]: @jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors-rau24i4w0v4 0:29:02
[15]: @jblow-2014-12-11-q-iteration-arrays-uninitialized-values-enums 0:18:43
[16]: @reddit-2026-03-27-does-jai-have-anything-like-bit-ocqemk0
[17]: @jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt 0:23:14
[18]: @jblow-stream-2025-03-17-documentholio 1:38:37
