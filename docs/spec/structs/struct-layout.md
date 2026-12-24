# Struct layout and data layout

Alignment, padding, packing, size, placement, SOA and bitfields.

## Field order

Jai does not optimize struct layout. The compiler may insert padding between fields but does not reorder them, so the declared field order is the memory order. The order of members can affect alignment.[1][2][3][4][5]

## Padding and alignment

Structs are padded so that their fields are aligned. The padding is C-style, so a field can occupy existing padding without increasing the size of the struct. Compiler directives can control struct padding and alignment manually.[6][7][8]

jaic also accepts `#align N` before the body of a struct or union. It raises the alignment of the whole type and rounds its size up to a multiple of it, so the elements of an array of it are aligned too.

```jai
Vertex :: struct #align 16 {
    x, y, z: float;
}

#assert size_of(Vertex) == 16 && align_of(Vertex) == 16;
#assert size_of([4] Vertex) == 64;

Line :: struct (T: Type, ALIGNMENT: int) #align ALIGNMENT {
    value: T;
}
```

- `N` is a constant power of two of at most 4096, at least as large as the alignment the members need. Anything else is an error.
- `N` can use the struct's parameters.
- It can stand with `#type_info_none` and the other directives of a struct header, in any order.
- With `#no_padding` the size must be a multiple of `N` already.
- `Type_Info_Struct.alignment` holds the alignment. `Code_Struct.alignment` holds it in checked code, and in unchecked code when `N` is a number.
- Locals, globals and members are aligned, and so is `NewArray`.
- Allocators promise 16-byte alignment. For a type that needs more, `New`, dynamic arrays and the standard containers check the pointer they get and assert when it is not aligned. Give them an allocator that aligns that far, such as a `Pool` with its `alignment` set.
- `Handle_Pool` and `Object_Pool` reject such a type at compile time.

A member can also sit below its type's alignment, with `#align N` on it or in a `#no_padding` struct. Reading and writing it through the struct assumes no alignment. An `Any` or a by-value argument made from it holds an aligned copy. A pointer to it, such as `*p.d` or a view of an array member, is used like any other pointer, so on a target that faults on unaligned access, copy the value out instead of passing the pointer on. The atomic operations take such a pointer too and need it aligned: some targets fault and others lose speed or atomicity, so keep a member used atomically at its natural alignment.

## Size

The byte size of a struct counts the storage for every member plus any padding between members. The target platform does not determine that size. A struct cannot be sized until the types of all its members are known, and the compiler derives the size from those member types.[9][10][11][12]

## Placement

`#place` places a struct field at a specified storage location, and it can also place a contained struct.[13][14]

```jai
#place _11; floats: [9]
```

A `#place a` directive within a struct makes the following declaration overlap the storage starting at member `a`, which gives a second view of that same storage.[15]

jaic still accepts `#place` but warns that it is deprecated. The current spelling is `#overlay(a)` written before the member that shares the storage, as in `#overlay(_11) floats: [9] float;`.

## Packing and bit fields

Smaller member types are not packed together. Bit fields in the C style are absent from the language.[16][17]

## Internal and exposed layout

The compiler keeps an internal layout for struct values and converts between it and a separately defined layout that the language exposes. The offsets of struct fields must match the offsets that type info reports.[18][19]

## Struct of arrays

The language has no built-in struct-of-arrays or array-of-structs layout, because the original SOA/AOS feature was removed.[20][21]

[1]: @jblow-2014-12-11-q-iteration-arrays-uninitialized-values-enums 0:18:30
[2]: @valigo-2025-10-19-test-runner-from-scratch-advanced 2:38:23
[3]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 6:26:08
[4]: @jblow-stream-2020-06-22-compiler-lets-documenting 0:24:37
[5]: @jblow-stream-2019-01-29-game-engine-programming-animation-improvements 0:30:11
[6]: @tsoding-daily-2023-06-27-do-we-even-need-garbage-collector 1:30:08
[7]: @jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long 3:05:34
[8]: @jblow-stream-2020-06-22-compiler-lets-documenting 1:31:14
[9]: @jblow-stream-2020-06-22-compiler-lets-documenting 1:29:42
[10]: @jblow-stream-2020-06-22-compiler-lets-documenting 1:30:07
[11]: @jblow-stream-2019-09-04-working-that-compiler-stuff-3 3:42:16
[12]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 3:30:51
[13]: @jblow-2023-05-15-treemap-viewer-part-3 3:33:05
[14]: @jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors-rau24i4w0v4 0:29:02
[15]: @reddit-2023-12-07-im-porting-piece-code-that-was-kcdcdrs
[16]: @jblow-2014-12-11-q-iteration-arrays-uninitialized-values-enums 0:18:43
[17]: @reddit-2026-03-27-does-jai-have-anything-like-bit-ocqemk0
[18]: @jblow-stream-2021-09-16-value 1:04:12
[19]: @jblow-stream-2019-09-04-compiler-big-structural-changes 2:03:11
[20]: @jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt 0:23:14
[21]: @jblow-stream-2025-03-17-documentholio 1:38:37
