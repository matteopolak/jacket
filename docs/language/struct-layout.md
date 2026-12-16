# Struct layout and data layout

Alignment, padding, packing, size, placement, SOA and bitfields.

## Field order

Jai does not optimize struct layout. The compiler may insert padding between fields but does not reorder them, so the declared field order is the memory order. The order of members can affect alignment. [@jblow-2014-12-11-q-iteration-arrays-uninitialized-values-enums, 0:18:30] [@valigo-2025-10-19-test-runner-from-scratch-advanced, 2:38:23] [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 6:26:08] [@jblow-stream-2020-06-22-compiler-lets-documenting, 0:24:37] [@jblow-stream-2019-01-29-game-engine-programming-animation-improvements, 0:30:11]

## Padding and alignment

Structs are padded so that their fields are aligned. The padding is C-style, so a field can occupy existing padding without increasing the size of the struct. Compiler directives can control struct padding and alignment manually. [@tsoding-daily-2023-06-27-do-we-even-need-garbage-collector, 1:30:08] [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 3:05:34] [@jblow-stream-2020-06-22-compiler-lets-documenting, 1:31:14]

## Size

The byte size of a struct counts the storage for every member plus any padding between members. The target platform does not determine that size. A struct cannot be sized until the types of all its members are known, and the compiler derives the size from those member types. [@jblow-stream-2020-06-22-compiler-lets-documenting, 1:29:42] [@jblow-stream-2020-06-22-compiler-lets-documenting, 1:30:07] [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 3:42:16] [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 3:30:51]

## Placement

`#place` places a struct field at a specified storage location, and it can also place a contained struct. [@jblow-2023-05-15-treemap-viewer-part-3, 3:33:05] [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors-rau24i4w0v4, 0:29:02]

```jai
#place _11; floats: [9]
```

A `#place a` directive within a struct makes the following declaration overlap the storage starting at member `a`, which gives a second view of that same storage. [@reddit-2023-12-07-im-porting-piece-code-that-was-kcdcdrs]

jaic still accepts `#place` but warns that it is deprecated. The current spelling is `#overlay(a)` written before the member that shares the storage, as in `#overlay(_11) floats: [9] float;`.

## Packing and bit fields

Smaller member types are not packed together. Bit fields in the C style are absent from the language. [@jblow-2014-12-11-q-iteration-arrays-uninitialized-values-enums, 0:18:43] [@reddit-2026-03-27-does-jai-have-anything-like-bit-ocqemk0]

## Internal and exposed layout

The compiler keeps an internal layout for struct values and converts between it and a separately defined layout that the language exposes. The offsets of struct fields must match the offsets that type info reports. [@jblow-stream-2021-09-16-value, 1:04:12] [@jblow-stream-2019-09-04-compiler-big-structural-changes, 2:03:11]

## Struct of arrays

The language has no built-in struct-of-arrays or array-of-structs layout, because the original SOA/AOS feature was removed. [@jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt, 0:23:14] [@jblow-stream-2025-03-17-documentholio, 1:38:37]
