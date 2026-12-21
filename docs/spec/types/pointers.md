# Pointers

Pointers, dereferencing, relative pointers and null.

## Pointer types

The `*` symbol is placed in front of the pointed-to type to form a pointer type. Declaring such a pointer type does not require knowing the size of the type it points to. A pointer type can be built on a type that is fixed at compile time. The example declares `manager` as a variable of pointer type to `Entity_Manager`.[1][2][3]

```jai
manager: *Entity_Manager
```

Every pointer occupies 8 bytes. A void pointer accepts any other pointer through an implicit conversion, so assigning one to it needs no explicit cast.[4][5]

## Addresses and parameters

Jai uses one symbol for both pointers and taking addresses. Taking a pointer to a value allows code to modify the value through it, while otherwise the code works on a copy.[6][7]

Calls must supply a pointer for every parameter declared with a pointer type. Passing a pointer lets the callee change the value it refers to. A parameter that lets a procedure alter an array's contents takes the form of a fixed-size array reached through a pointer.[8][9][10]

## Dereferencing

The postfix `.*` operator dereferences a pointer (`*x` takes an address, and `<<p` is a deprecated older spelling of `p.*`). Placing a dereference on the left of an assignment stores into the pointed-to value. The example below reads the value through `value_pointer`, replaces a negative value with zero, and writes the result back through the same pointer.[11][12][13]

```jai
value := value_pointer.*;
if value < 0 value = 0;
value_pointer.* = value;
```

## Implicit dereference

An implicit dereference is associated with a call to a function whose parameter is automatically dereferenced. In an assignment, an implicit dereference takes the form of an implicit cast combined with a pointer-dereference operation. An expression of type `u8` used where `[] u8` is expected is reported as a mismatch in levels of indirection. Only structs are auto-dereferenced.[14][15][16][17]

## Pointer arithmetic

Subtracting one pointer from another may produce an integer giving the distance between them. The `+=` operator can be applied to `cursor.data`, as the example below shows.[18][19]

```jai
cursor.data += one
```

## Constant pointers

A pointer counts as known at compile time if its value is fixed at that point, or if the linker will later rewrite it. Adding a constant to a pointer, or subtracting one, produces a constant. An offset added to a constant pointer may still keep that pointer known during compilation. Casting a constant pointer to another pointer type keeps the result constant.[20][21][22][23]

Dereferencing a constant pointer does not produce a constant. The result of subtracting one pointer from another is not constant either.[21]

## Ownership

The ownership mark is not part of the language: `*!` is rejected. It was an early design idea in which a pointer carrying an exclamation mark denotes ownership and the compiler can find some ownership errors statically. Jai has no smart pointer types.[24][25][26]

## Relative pointers

jaic does not implement relative pointers yet: `*~` is rejected by the parser, so the rules below describe Jai but are not checked by the spec tests.

### Representation

A relative pointer holds a signed integer offset, measured from the address of the pointer's own storage, to its target. Because the offset is signed, the target can lie before or after the pointer. Its stored form is an integer, so no fix-up is needed once the data has been loaded or sent. No value that lacks a memory location can be a relative pointer.[27][28][29][30]

### Range

Writing `*~$32` before the pointed-to type makes the offset a signed 32-bit value. With that offset, the target can lie up to 2GB before or after the pointer's storage location, and a signed 16-bit offset reaches 32767 bytes in either direction.[31][27]

```jai
p: *~$32 float;
```

### Dereference and casts

The result of dereferencing a relative pointer is the value it targets. A relative pointer kept in a struct yields a non-relative pointer when dereferenced. Relative pointers are unavailable for fixed arrays. A relative pointer cast to a pointer to `float` yields the value a full-size pointer would give. Taking the address of `p` with `*` and casting it to `*s32` exposes the stored integer.[32][33][34][35][28]

```jai
spy := cast(*s32) *p;
```

### Overflow

At present, assigning through a relative pointer is not checked for overflow. An out-of-range assignment can go unnoticed, and its effect surfaces only when a later read occurs.[36][37]

### Null

A relative pointer whose stored integer is zero points at null. Printing a relative pointer gives the same output as printing an ordinary pointer, and printing a null relative pointer prints `null`.[38][39]

## Relative strings

A string or an array may use a relative representation when it contains pointers. A full-sized string can be turned into a relative string and returned to full size. A relative string converts implicitly to an absolute string, as the example below shows.[40][41][42]

```jai
s: string = holder.names[2];
```

[1]: @jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza 1:59:26
[2]: @jblow-stream-2019-05-15-working-that-compiler-stuff-4 1:39:50
[3]: @jblow-stream-2019-01-29-compiler-demo-small-features-improvements 0:49:20
[4]: @jblow-stream-2020-12-04-programming-oceananigans-8 1:15:13
[5]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 0:48:02
[6]: @andreherman-2026-11-18-pong-from-scratch-jai-1 1:02:52
[7]: @jblow-stream-2025-02-07-drilling-holes-ocean 1:18:07
[8]: @andreherman-2026-11-26-pong-from-scratch-jai-2-final 0:53:18
[9]: @andreherman-2026-11-26-pong-from-scratch-jai-2-final 0:53:10
[10]: @judah-2024-07-03-random-compile-time-bindings-generator-jai 0:05:24
[11]: @valigo-2026-05-19-world-not-ready-jai 0:30:41
[12]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 0:22:16
[13]: @jblow-2023-05-09-improving-invaders 1:04:51
[14]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 1:14:30
[15]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 0:22:10
[16]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 4:10:02
[17]: @jblow-2023-05-11-improving-invaders 0:09:32
[18]: @jblow-2020-01-15-compiler-livestream-using-metaprogramming-scan 0:16:27
[19]: @jblow-stream-2021-10-02-line-must-be-drawn-here-jean 4:54:12
[20]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:18:53
[21]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:39:24
[22]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:20:02
[23]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:00:33
[24]: @jblow-2014-09-19-ideas-about-new-programming-language-games 0:53:44
[25]: @jblow-2014-09-19-ideas-about-new-programming-language-games 0:53:32
[26]: @steven-mccauley-2026-11-22-learning-jai-programming-episode-5 0:41:46
[27]: @jblow-stream-2022-01-10-delivering-value-people 1:33:57
[28]: @jblow-stream-2022-01-10-delivering-value-people 0:50:02
[29]: @jblow-stream-2022-01-10-delivering-value-people 1:44:17
[30]: @jblow-stream-2019-01-29-compiler-debugging-simplification-4 0:57:31
[31]: @jblow-stream-2022-01-10-delivering-value-people 0:47:01
[32]: @jblow-stream-2021-05-15-bugsnax-from-mailbag 2:00:30
[33]: @jblow-clips-2026-11-20-jonathan-blow-why-cs-declaration-syntax 0:09:18
[34]: @jblow-stream-2022-01-10-delivering-value-people 2:26:19
[35]: @jblow-stream-2022-01-10-delivering-value-people 1:29:37
[36]: @jblow-stream-2022-01-10-delivering-value-people 2:06:42
[37]: @jblow-stream-2022-01-10-delivering-value-people 2:07:05
[38]: @jblow-stream-2022-01-10-delivering-value-people 1:13:09
[39]: @jblow-stream-2022-01-10-delivering-value-people 0:47:22
[40]: @jblow-stream-2022-01-10-delivering-value-people 1:34:53
[41]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 4:12:55
[42]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 2:46:19
