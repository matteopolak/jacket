# Pointers

Pointers, dereferencing, relative pointers and null.

## Pointer types

A pointer type places `*` in front of the type it points to, and the star belongs to the type rather than to the variable name, which differs from C. The example below declares a variable whose type is a pointer to `Entity_Manager`.[1][2]

```jai
manager: *Entity_Manager
```

Declaring a pointer type does not require the size of the type it points to. Pointer types are built on types that are constant at compile time. In Jai, a pointer occupies 8 bytes. A void pointer receives other pointers through implicit conversion.[3][4][5][6]

## Dereference

A pointer is dereferenced by prefixing it with the `*` operator, and an explicit pointer dereference is a unary operator. The same symbol is also used to take the address of a value. After a pointer is retargeted to `uint32`, dereferencing it produces an integer-typed value rather than a float.[7][8][9][10]

Postfix `.*` is another way to dereference a pointer, and used as an operand it evaluates to the value stored at the pointer's target. The example below copies the value behind `sp` into a new variable `s`.[11]

```jai
s := sp.*;
```

When `.*` stands on the left side of an assignment, the assignment stores through the pointer. The example below writes `pair_index` into the location that `val` refers to.[12]

```jai
val.* = pair_index;
```

Reading and writing through a pointer both use the prefix `*`. The example below reads the value at `value_pointer`, sets it to zero when it is negative, and writes it back through the pointer.[13]

```jai
value := *value_pointer;
if value < 0 value = 0;
*value_pointer = value;
```

## Auto-dereference

Only structs are subject to auto-dereference. A parameter can be marked for automatic dereference, and calling a function with such a parameter is an implicit dereference.[14][15]

## Pointer arithmetic and constant pointers

Subtracting one pointer from another may produce an integer giving the difference between the two addresses. A pointer counts as constant if its value is settled during compilation, or if the linker rewrites it afterwards. A constant added to a pointer, or subtracted from one, gives a constant result, and a constant offset applied to a constant pointer keeps it known at compile time. Casting a constant pointer to another pointer type keeps it constant. Reading the value behind a constant pointer yields a non-constant result, and the difference of two pointers is non-constant.[16][17][18][19][20]

## Null

Assigning `null` to a pointer clears the value it stored. The example below assigns `null` to a pointer variable of type `*s64`.[21]

```jai
n2 := New(int);   // (5)
n2 = null;  // (7) to really wipe out the previous value in that memory location
```

A pointer is compared with `null` using `==` in an `if` condition, and using `!=` in an `assert`, which holds when the pointer is not null.[22][23]

A struct declared without a value has its pointer members set to `null`, so printing it shows each pointer as null. The count of an empty array literal is 0, and its data pointer is displayed as null.[24][25]

## Pointer parameters

Passing a pointer lets the function modify the value the pointer refers to, whereas passing a value gives the function a copy. A call must supply a pointer whenever the parameter type is a pointer. A callee that must modify an array needs an argument typed as a pointer to an array of fixed length.[26][27][28]

## Relative pointers

### Declaration

A relative pointer type uses the `*~` modifier, followed by the offset type and then the pointed-to type, as in `*~s16 s64`. With `*~$32`, the offset is a signed 32-bit integer. Relative pointers cannot be used with fixed arrays. The example below declares a relative pointer to `float`.[29][30][31]

```jai
p: *~$32 float;
```

### Representation

A relative pointer stores a signed integer offset counted from its own storage address, so the target may precede or follow that address. Since the stored value is an integer, no repair step is needed when the enclosing data is loaded or sent elsewhere.[32][33][34]

### Range

A relative pointer with a signed 32-bit offset can address targets up to 2GB away in either direction from its storage location. A signed 16-bit offset limits the target to 32767 bytes before or after the storage location.[30][32]

### Targets, null and printing

A value with no memory location cannot be the target of a relative pointer. A relative pointer whose integer value is zero refers to null. Printing a relative pointer produces the same output as printing an ordinary pointer, and a null one appears as `null`.[35][36][37]

### Reading and casting

Dereferencing a relative pointer yields the value it refers to. Dereferencing a relative pointer that is stored inside a struct yields a non-relative pointer. The example below declares `pint` as a relative pointer to `s64` and initializes it from `*my_int`.[29][38]

```jai
pint : *~s16 s64 = *my_int;
```

A relative pointer's stored integer can be read by casting the address of the pointer to `*s32`. Converting a relative pointer to a `float` pointer yields the same value that a full-size pointer would give. The example below casts `*p` to `*s32` and assigns the result to `spy`.[33][39]

```jai
spy := cast(*s32) *p;
```

## Relative strings

A string or array that contains pointers can use a relative representation. A full-size string converts to a relative string, and the reverse conversion is supported. A string whose type gives no relative-pointer information is handled as an ordinary string. A relative string converts implicitly to an absolute string. The example below assigns `holder.names[2]` to a `string` variable.[40][41][42][43]

```jai
s: string = holder.names[2];
```

## Smart pointers

Jai does not provide smart pointers or automatic error handling. The programmer is responsible for managing these concerns.[44]

## Errors

Supplying a `u8` expression where a `[] u8` is required makes the compiler report a mismatch in levels of indirection. No overflow check is performed on writes through a relative pointer, so an out-of-range write can fail silently and the failure appears only when the value is later read.[45][46][47]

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
[29]: @jblow-stream-2021-05-15-bugsnax-from-mailbag 2:00:30
[30]: @jblow-stream-2022-01-10-delivering-value-people 0:47:01
[31]: @jblow-stream-2022-01-10-delivering-value-people 2:26:19
[32]: @jblow-stream-2022-01-10-delivering-value-people 1:33:57
[33]: @jblow-stream-2022-01-10-delivering-value-people 0:50:02
[34]: @jblow-stream-2022-01-10-delivering-value-people 1:44:17
[35]: @jblow-stream-2019-01-29-compiler-debugging-simplification-4 0:57:31
[36]: @jblow-stream-2022-01-10-delivering-value-people 1:13:09
[37]: @jblow-stream-2022-01-10-delivering-value-people 0:47:22
[38]: @jblow-clips-2026-11-20-jonathan-blow-why-cs-declaration-syntax 0:09:18
[39]: @jblow-stream-2022-01-10-delivering-value-people 1:29:37
[40]: @jblow-stream-2022-01-10-delivering-value-people 1:34:53
[41]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 4:12:55
[42]: @jblow-2017-05-25-q-relative-pointers 0:11:56
[43]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 2:46:19
[44]: @valigo-2025-02-22-jai-enterprise-opengl-can-we-actually 5:36:35
[45]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 4:10:02
[46]: @jblow-stream-2022-01-10-delivering-value-people 2:06:42
[47]: @jblow-stream-2022-01-10-delivering-value-people 2:07:05
