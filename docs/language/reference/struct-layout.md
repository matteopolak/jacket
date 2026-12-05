# Struct layout and data layout

Alignment, padding, packing, size, placement, SOA and bitfields.

## Member layout

Members are laid out in the order they are declared, padding may be inserted between them, and fields are never reordered. [@valigo-2025-10-19-test-runner-from-scratch-advanced, 2:38:23]

The compiler does not optimize struct layout, because the programmer sets the field order in memory. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 6:26:08]

The compiler does not pack members of smaller types together. [@jblow-2014-12-11-q-iteration-arrays-uninitialized-values-enums, 0:18:43]

## Padding and alignment

Jai pads structs so that their fields are aligned. [@tsoding-daily-2023-06-27-do-we-even-need-garbage-collector, 1:30:08]

Compiler directives let the programmer set a struct's padding and alignment by hand. [@jblow-stream-2020-06-22-compiler-lets-documenting, 1:31:14]

Member order can change the alignment of a struct. [@jblow-stream-2019-01-29-game-engine-programming-animation-improvements, 0:30:11]

## Struct size

A struct's size includes the storage for all of its members and any padding between them. [@jblow-stream-2020-06-22-compiler-lets-documenting, 1:29:42]

A struct's size does not depend on the target platform. [@jblow-stream-2020-06-22-compiler-lets-documenting, 1:30:07]

The compiler computes a struct's size from the types of its members, and a struct has no size until the types of its members are known. [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 3:30:51] [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 3:42:16]

## Placement

The `#place` directive sets the storage location of a struct field. [@jblow-2023-05-15-treemap-viewer-part-3, 3:33:05]

```jai
#place _11; floats: [9]
```

Inside a struct, `#place a` makes the declaration after it overlap storage starting at member `a`, creating a second view of that data. [@reddit-2023-12-07-im-porting-piece-code-that-was-kcdcdrs]

## Unsupported features

Jai has no built-in struct-of-arrays or array-of-structs feature. [@jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt, 0:23:14] [@jblow-stream-2025-03-17-documentholio, 1:38:37]

Jai does not provide C-like bit fields. [@reddit-2026-03-27-does-jai-have-anything-like-bit-ocqemk0]
