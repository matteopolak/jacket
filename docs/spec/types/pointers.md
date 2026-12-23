# Pointers

Pointers, dereferencing, relative pointers and null.

## Pointer types

A pointer type puts `*` in front of the type it points to. The star belongs to the type rather than to the variable name, unlike in C. The example below declares a variable whose type is a pointer to `Entity_Manager`.[1][2]

```jai
manager: *Entity_Manager
```

Declaring a pointer type does not require the size of the type it points to. A pointer occupies 8 bytes on 64-bit targets. Any pointer converts implicitly to `*void`.[3][4][5][6]

## Dereference

A pointer is dereferenced with a postfix `.*`, and a prefix `*` takes the address of a value. After a pointer is cast to `*u32`, dereferencing it gives an integer rather than a float.[7][8][9][10]

As an operand, `p.*` is the value stored at the target. The example below copies the value behind `sp` into a new variable `s`.[11]

```jai
s := sp.*;
```

When `.*` stands on the left side of an assignment, the assignment stores through the pointer. The example below writes `pair_index` into the location that `val` refers to.[12]

```jai
val.* = pair_index;
```

The example below reads the value at `value_pointer`, sets it to zero when it is negative and writes it back. The older prefix form `<<p` still works but is deprecated.[13]

```jai
value := value_pointer.*;
if value < 0 value = 0;
value_pointer.* = value;
```

## Auto-dereference

Member access through a pointer to a struct dereferences it automatically, so `p.x` works when `p` is a `*Point`. Only one level is dereferenced this way.[14][15]

## Pointer arithmetic and constant pointers

Subtracting one pointer from another gives an integer difference. A pointer is constant if its value is settled during compilation, or if the linker fills it in. Adding a constant to a constant pointer, or casting it to another pointer type, keeps it constant. Reading the value behind a constant pointer gives a non-constant result, and so does subtracting two pointers.[16][17][18][19][20]

## Null

Assigning `null` to a pointer replaces the address it held. It does not free the memory the pointer referred to.[21]

```jai
n := New(int);
free(n);
n = null;
```

A pointer is compared with `null` using `==` or `!=`, as in an `if` condition or an `assert`.[22][23]

A struct declared without a value and without default values has its pointer members set to `null`. An empty array literal has count 0 and a null data pointer.[24][25]

## Pointer parameters

Passing a pointer lets a procedure modify the value it points to, while passing a value does not. A parameter of pointer type needs a pointer argument: the address is not taken for you.[26][27][28]

## Relative pointers

Relative pointer types (`*~`) were removed from the language.[29] The `Relative_Pointers` module provides relative pointers and strings as library types. The rest of this section describes the removed syntax, which older programs use.

### Declaration

A relative pointer type uses the `*~` modifier, followed by the offset type and then the pointed-to type, as in `*~s16 s64`. With `*~$32`, the offset is a signed 32-bit integer. Relative pointers cannot be used with fixed-size arrays. The example below declares a relative pointer to `float`.[30][31][32]

```jai
p: *~$32 float;
```

### Representation

A relative pointer stores a signed integer offset counted from its own storage address, so the target may precede or follow that address. Since the stored value is an integer, no repair step is needed when the enclosing data is loaded or sent elsewhere.[33][34][35]

### Range

A relative pointer with a signed 32-bit offset can address targets up to 2GB away in either direction from its storage location. A signed 16-bit offset limits the target to 32767 bytes before or after the storage location.[31][33]

### Targets, null and printing

A value with no memory location cannot be the target of a relative pointer. A relative pointer whose integer value is zero refers to null. Printing a relative pointer produces the same output as printing an ordinary pointer, and a null one appears as `null`.[36][37][38]

### Reading and casting

Dereferencing a relative pointer yields the value it refers to. Dereferencing a relative pointer that is stored inside a struct yields a non-relative pointer. The example below declares `pint` as a relative pointer to `s64` and initializes it from `*my_int`.[30][39]

```jai
pint : *~s16 s64 = *my_int;
```

A relative pointer's stored integer can be read by casting the address of the pointer to `*s32`. Converting a relative pointer to a `float` pointer yields the same value that a full-size pointer would give. The example below casts `*p` to `*s32` and assigns the result to `spy`.[34][40]

```jai
spy := cast(*s32) *p;
```

## Relative strings

A string or array, which contains a pointer, can use a relative representation. Conversions exist both ways between a full-size string and a relative one, and a relative string converts implicitly to a full-size one. The example below assigns `holder.names[2]` to a `string` variable.[41][42][43][44]

```jai
s: string = holder.names[2];
```

## Smart pointers

Jai has no smart pointers, so the program manages memory itself.[45]

## Errors

Passing a `u8` where a `[] u8` is required is a type mismatch. A write through a relative pointer is not checked for overflow, so an offset that does not fit fails silently and shows up only when the value is read.[46][47][48]

[1]: @jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza 1:59:26
[2]: @jblow-clips-2026-11-20-jonathan-blow-why-cs-declaration-syntax 0:13:38
[3]: @jblow-stream-2019-05-15-working-that-compiler-stuff-4 1:39:50
[4]: @jblow-stream-2019-01-29-compiler-demo-small-features-improvements 0:49:20
[5]: @raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation-jfadhzhge8 1:45:18
[6]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 0:48:02
[7]: @valigo-2026-05-19-world-not-ready-jai 0:30:41
[8]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 0:22:16
[9]: @andreherman-2026-11-18-pong-from-scratch-jai-1 1:02:52
[10]: @tsoding-daily-2023-02-22-i-thought-this-was-impossible-without 0:22:25
[11]: @52gearsent-svg/focus modules/uniform/parse.jai:2148
[12]: @44434241/editool main.jai:826
[13]: @jblow-2023-05-09-improving-invaders 1:04:51
[14]: @jblow-2023-05-11-improving-invaders 0:09:32
[15]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 1:14:30
[16]: @jblow-2020-01-15-compiler-livestream-using-metaprogramming-scan 0:16:27
[17]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:18:53
[18]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:20:02
[19]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:39:24
[20]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:00:33
[21]: @ivo-balbaert/the_way_to_jai examples/11/11.4_memory.jai:23
[22]: @ivo-balbaert/the_way_to_jai examples/33/33.5_gl_sdl.jai:15
[23]: @ivo-balbaert/the_way_to_jai examples/33/33.8_load_font.jai:10
[24]: @ivo-balbaert/the_way_to_jai examples/17/17.16_recursive_this.jai:15
[25]: @ivo-balbaert/the_way_to_jai examples/18/18.1_array_literals.jai:38
[26]: @jblow-stream-2025-02-07-drilling-holes-ocean 1:18:07
[27]: @andreherman-2026-11-26-pong-from-scratch-jai-2-final 0:53:18
[28]: @judah-2024-07-03-random-compile-time-bindings-generator-jai 0:05:24
[29]: @jblow-stream-2025-03-17-documentholio 1:39:44
[30]: @jblow-stream-2021-05-15-bugsnax-from-mailbag 2:00:30
[31]: @jblow-stream-2022-01-10-delivering-value-people 0:47:01
[32]: @jblow-stream-2022-01-10-delivering-value-people 2:26:19
[33]: @jblow-stream-2022-01-10-delivering-value-people 1:33:57
[34]: @jblow-stream-2022-01-10-delivering-value-people 0:50:02
[35]: @jblow-stream-2022-01-10-delivering-value-people 1:44:17
[36]: @jblow-stream-2019-01-29-compiler-debugging-simplification-4 0:57:31
[37]: @jblow-stream-2022-01-10-delivering-value-people 1:13:09
[38]: @jblow-stream-2022-01-10-delivering-value-people 0:47:22
[39]: @jblow-clips-2026-11-20-jonathan-blow-why-cs-declaration-syntax 0:09:18
[40]: @jblow-stream-2022-01-10-delivering-value-people 1:29:37
[41]: @jblow-stream-2022-01-10-delivering-value-people 1:34:53
[42]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 4:12:55
[43]: @jblow-2017-05-25-q-relative-pointers 0:11:56
[44]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 2:46:19
[45]: @valigo-2025-02-22-jai-enterprise-opengl-can-we-actually 5:36:35
[46]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 4:10:02
[47]: @jblow-stream-2022-01-10-delivering-value-people 2:06:42
[48]: @jblow-stream-2022-01-10-delivering-value-people 2:07:05
