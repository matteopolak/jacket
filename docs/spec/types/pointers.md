# Pointers

Pointers, dereferencing, relative pointers and null.

## Pointer types

The `*` symbol precedes the pointed-to type in a pointer type. A pointer type may be formed from a type known during compilation. Declaring a pointer type does not require the size of the pointed-to type, and pointers in Jai occupy 8 bytes. The declaration below gives `manager` the type `*Entity_Manager`.[1][2][3][4]

```jai
manager: *Entity_Manager
```

## Address-taking and dereference

Jai uses the `*` symbol for both pointer types and address-taking. Taking a pointer to a value lets code change the pointed-to value, and otherwise the code works on a copy of the value.[5][6]

The `*` operator applied to a pointer yields the value at the location the pointer refers to, and an explicit dereference is a unary operator. Writing `*value_pointer` on the left of an assignment stores into that location.[7][8][9]

```jai
value := *value_pointer;
if value < 0 value = 0;
*value_pointer = value;
```

## Null

A struct declared without a value gives each of its pointer members the value null. An empty array literal has a count of 0, and its data pointer is null.[10][11]

Setting a `*s64` variable to `null` clears it. An `if` condition can test a pointer against `null` with `==`, and an assertion using `!=` passes for any pointer that is not `null`.[12][13][14]

```jai
if window == null {
```

## Passing pointers to functions

When a parameter has a pointer type, the argument at the call site must be a pointer. A pointer parameter lets the callee change the state it receives, because writing through the pointer changes the original value. To let a callee alter an array, the parameter has a pointer type that refers to a fixed-size array.[15][16][17][18]

## Implicit dereference and casts

Only struct types are auto-dereferenced. Pointers to strings and arrays are not auto-dereferenced.[19][20]

Calling a function with a parameter that is dereferenced automatically is an implicit dereference. A void pointer performs implicit casts on pointers of other types. Using an expression of type `u8` where `[] u8` is expected is an error, which the compiler reports as a mismatch in levels of indirection.[21][22][23]

## Constant pointers

A pointer is treated as known at compile time if its value is fixed by then, or if the linker fills it in later. Casting a constant pointer to another pointer type keeps it constant. Reading the value a constant pointer refers to gives a non-constant result.[24][25][26]

## Pointer arithmetic

Adding a constant to a pointer, or subtracting one, produces a constant. The result of pointer subtraction does not count as a constant. Subtracting pointers may give an integer expressing how far apart they are. The `+=` operator can increment `cursor.data`.[26][27][28]

```jai
cursor.data += one
```

## Relative pointers

### Declaration and storage

A relative pointer holds a signed integer that measures the distance from its own storage location to its target, so the target can lie before or after the pointer. Because the stored value is an integer, loading or transmitting data containing it requires no fixup. The `*~` form is followed by the offset type and then the pointed-to type, and `*~$32` makes the offset an `s32`. The declaration below gives `p` a relative pointer to `float`.[29][30][31][32]

```jai
p: *~$32 float;
```

### Range

With a signed 32-bit offset, a relative pointer reaches 2GB in either direction from its storage location. With a signed 16-bit offset, it reaches 32767 bytes in either direction.[31][33]

### Assignment

Assignments to a relative pointer are not checked for overflow. An out-of-range assignment can fail silently, and the fault is noticed only on a later read of the value.[34][35]

### Null values

A relative pointer whose stored integer is zero points at null. A relative pointer prints the same way a non-relative pointer does, and printing a null relative pointer shows `null`.[36][37]

```jai
p: *~$32 float = null;
print("p is %\n", p);
```

### Dereference and casts

Dereferencing a relative pointer gives access to the value it targets, and dereferencing one held as a struct member produces a non-relative pointer. A relative pointer converted to a float pointer gives the same value a full-size pointer would give. Applying `*` to `p` and casting the result to `*s32` exposes the integer that `p` stores.[32][38][39][29]

```jai
spy := cast(*s32) *p;
```

### Restrictions

Relative pointers cannot be used with fixed arrays. A value that has no memory location cannot be a relative pointer.[40][41]

## Relative strings

A string or array may take a relative representation when it holds pointers. A string whose type is not marked as relative is treated as an ordinary string. A cast converts a full-sized string to a relative string, and the reverse cast is supported. A relative string converts implicitly to an absolute string.[42][43][44][45]

```jai
s: string = holder.names[2];
```

## Smart pointers

Jai has no smart pointer types. It also provides no automatic error handling, so the programmer remains responsible for those concerns.[46][47]

[1]: @jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza 1:59:26
[2]: @jblow-stream-2019-01-29-compiler-demo-small-features-improvements 0:49:20
[3]: @jblow-stream-2019-05-15-working-that-compiler-stuff-4 1:39:50
[4]: @raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation-jfadhzhge8 1:45:18
[5]: @andreherman-2026-11-18-pong-from-scratch-jai-1 1:02:52
[6]: @jblow-stream-2025-02-07-drilling-holes-ocean 1:18:07
[7]: @valigo-2026-05-19-world-not-ready-jai 0:30:41
[8]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 0:22:16
[9]: @jblow-2023-05-09-improving-invaders 1:04:51
[10]: @ivo-balbaert/the_way_to_jai examples/17/17.16_recursive_this.jai:15
[11]: @ivo-balbaert/the_way_to_jai examples/18/18.1_array_literals.jai:38
[12]: @ivo-balbaert/the_way_to_jai examples/11/11.4_memory.jai:23
[13]: @ivo-balbaert/the_way_to_jai examples/33/33.5_gl_sdl.jai:15
[14]: @ivo-balbaert/the_way_to_jai examples/33/33.8_load_font.jai:10
[15]: @andreherman-2026-11-26-pong-from-scratch-jai-2-final 0:53:18
[16]: @andreherman-2026-11-29-space-invaders-from-scratch-jai-part 0:22:08
[17]: @andreherman-2026-11-26-pong-from-scratch-jai-2-final 0:53:10
[18]: @judah-2024-07-03-random-compile-time-bindings-generator-jai 0:05:24
[19]: @jblow-2023-05-11-improving-invaders 0:09:32
[20]: @jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt 0:22:39
[21]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 1:14:30
[22]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 0:48:02
[23]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 4:10:02
[24]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:18:53
[25]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:00:33
[26]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:39:24
[27]: @jblow-2020-01-15-compiler-livestream-using-metaprogramming-scan 0:16:27
[28]: @jblow-stream-2021-10-02-line-must-be-drawn-here-jean 4:54:12
[29]: @jblow-stream-2022-01-10-delivering-value-people 0:50:02
[30]: @jblow-stream-2022-01-10-delivering-value-people 1:44:17
[31]: @jblow-stream-2022-01-10-delivering-value-people 0:47:01
[32]: @jblow-stream-2021-05-15-bugsnax-from-mailbag 2:00:30
[33]: @jblow-stream-2022-01-10-delivering-value-people 1:33:57
[34]: @jblow-stream-2022-01-10-delivering-value-people 2:06:42
[35]: @jblow-stream-2022-01-10-delivering-value-people 2:07:05
[36]: @jblow-stream-2022-01-10-delivering-value-people 1:13:09
[37]: @jblow-stream-2022-01-10-delivering-value-people 0:47:22
[38]: @jblow-clips-2026-11-20-jonathan-blow-why-cs-declaration-syntax 0:09:18
[39]: @jblow-stream-2022-01-10-delivering-value-people 1:29:37
[40]: @jblow-stream-2022-01-10-delivering-value-people 2:26:19
[41]: @jblow-stream-2019-01-29-compiler-debugging-simplification-4 0:57:31
[42]: @jblow-stream-2022-01-10-delivering-value-people 1:34:53
[43]: @jblow-2017-05-25-q-relative-pointers 0:11:56
[44]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 4:12:55
[45]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 2:46:19
[46]: @steven-mccauley-2026-11-22-learning-jai-programming-episode-5 0:41:46
[47]: @valigo-2025-02-22-jai-enterprise-opengl-can-we-actually 5:36:35
