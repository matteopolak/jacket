# Pointers

Pointers, dereferencing, relative pointers and null.

## Pointer types

The `*` symbol precedes the pointed-to type in a pointer type. [@jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza, 1:59:26] [@jblow-stream-2026-06-25-delivering-value-people, 1:16:15] [@jblow-stream-2025-03-29-buying-melania-coin, 1:15:31]

```jai
manager: *Entity_Manager
```

A pointer type can be formed from a type that is fixed during compilation. [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 0:49:20]

Declaring a pointer type does not need the size of the type it points to. [@jblow-stream-2019-05-15-working-that-compiler-stuff-4, 1:39:50]

The same symbol, `*`, is used for pointer types and for address-taking. [@andreherman-2026-11-18-pong-from-scratch-jai-1, 1:02:52]

## Pointer size

In Jai, a pointer is 8 bytes on 64-bit CPUs. [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation-jfadhzhge8, 1:45:18] [@jblow-stream-2022-01-10-delivering-value-people, 0:17:52]

On 32-bit CPUs, a pointer is 4 bytes. [@jblow-stream-2022-01-10-delivering-value-people, 0:19:02]

## Dereference

A pointer is dereferenced with the `*` operator. [@valigo-2026-05-19-world-not-ready-jai, 0:30:41]

An explicit dereference is a unary operator. [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:22:16]

The `.*` suffix dereferences a pointer, and its result can be assigned to. [@valigo-2025-02-03-jai-programming-hunting-bugs-my-gaming, 1:23:28]

```jai
value := *value_pointer;
if value < 0 value = 0;
*value_pointer = value;
```

## Pointer arithmetic

Adding a constant to a pointer, or subtracting one from it, produces a constant. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:39:24]

The difference between two pointers is not a constant. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:39:24]

Subtracting one pointer from another may produce an integer for the distance between them. [@jblow-2020-01-15-compiler-livestream-using-metaprogramming-scan, 0:16:27]

## Constant pointers

A pointer counts as known at compile time when its value is available during compilation or when the linker fills it in. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:18:53]

An offset applied to a constant pointer may still leave the result known during compilation. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:20:02]

Dereferencing a constant pointer does not produce a constant. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:39:24]

A constant pointer cast to a different pointer type remains constant. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:00:33]

## Passing pointers to functions

At a call site, a parameter that expects a pointer must receive one. [@andreherman-2026-11-26-pong-from-scratch-jai-2-final, 0:53:18]

Passing a pointer lets a function change the value it refers to. [@andreherman-2026-11-26-pong-from-scratch-jai-2-final, 0:53:10] [@andreherman-2026-11-29-space-invaders-from-scratch-jai-part, 0:22:08]

Without a pointer, the receiving code gets a copy of the value. [@jblow-stream-2025-02-07-drilling-holes-ocean, 1:18:07]

Modifying an array argument inside a callee requires the parameter to be a pointer to an array of fixed length. [@judah-2024-07-03-random-compile-time-bindings-generator-jai, 0:05:24]

## Auto-dereference and implicit dereference

Only structs are auto-dereferenced. [@jblow-2023-05-11-improving-invaders, 0:09:32]

Calls to a function whose parameter is automatically dereferenced involve an implicit dereference. [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 1:14:30]

An implicit dereference in an assignment is treated as an implicit cast combined with a pointer dereference. [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:22:10]

## Void pointers

A void pointer takes other pointers through implicit casts. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:48:02]

## Pointer stability

A pointer into a hash table does not remain stable. [@jblow-stream-2026-05-25-compilerrrrrrr, 1:30:10]

## Unsupported features

Jai has no smart pointers or relative pointers. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:41:46] [@jblow-stream-2025-03-17-documentholio, 1:39:44]

Jai has no automatic error handling, and the programmer is responsible for it. [@valigo-2025-02-22-jai-enterprise-opengl-can-we-actually, 5:36:35]

## Errors

A value whose type is `u8`, placed where `[] u8` is expected, produces an error about mismatched indirection levels. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 4:10:02]
