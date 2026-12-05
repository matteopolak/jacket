# Unions and tagged unions

Union and tagged-union declarations and use.

## Declaration

A union is declared like a struct, with the `union` keyword in place of `struct`. The declaration can appear in any scope, covering procedure bodies and the top level. Members of a union may themselves be anonymous structs, and those anonymous structs may be nested. Anonymous unions are supported. [@episode-7-unions-2026-11-24-learning-jai-programming, 0:27:34] [@jblow-stream-2019-01-29-compiler-progress-report-demo, 0:52:40] [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:14:16] [@unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics, 0:51:06] [@jblow-stream-2023-08-21-compiler-x9vuzatca5c, 0:22:44]

## Memory layout

Fields of a union occupy the same memory, and at most one field of a union is active at a time, whereas a struct holds all of its fields at once. Local variables declared with a union type overlap in memory. Offset union notation resets the position in memory to the specified member. An empty union has a size of 4. A union value stored in a struct is copied as a whole when that struct is copied to another struct. [@episode-7-unions-2026-11-24-learning-jai-programming, 0:26:23] [@episode-7-unions-2026-11-24-learning-jai-programming, 0:27:40] [@jblow-stream-2019-01-29-compiler-progress-report-demo, 0:52:56] [@jblow-stream-2021-08-04-harvey-dent-can-we-trust-him, 1:05:24] [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 0:08:10] [@jblow-stream-2020-12-04-debug-then-maybe-lets-documenting-then, 2:06:40]

## Initialization

Aggregate initialization of a union sets just its first non-static data member, and an initializer list for a union holds a single member that sets that first member. Where an array-like member overlaps smaller members, every specified struct member is initialized, and the same storage can be initialized more than once. For unioned arrays, the compiler emits one extra overwrite. [@jblow-stream-2020-12-04-debug-then-maybe-lets-documenting-then, 2:54:16] [@jblow-stream-2020-07-23-compiler-working-stuff, 0:20:11] [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 2:10:20] [@jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals, 0:03:23]

## Constructors

A union can have constructors, and a constructor can initialize one member of the union. The type inferred for parameter `x` points at the union. [@jblow-2018-01-06-demo-enum-flags-unions-anonymous-structs, 0:12:51] [@jblow-stream-2019-01-29-compiler-progress-report-demo, 0:51:48]

## Tagged unions

A tagged union is represented as a struct. The tag value is not part of the struct's type. Code must switch on the tag explicitly to tell variants apart. Tagged union bindings are exported. [@jblow-stream-2026-03-21-compiler-bit-then-game-debugging, 0:41:37] [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 1:21:33] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 2:35:58] [@jblow-stream-2026-03-21-compiler-bit-then-game-debugging, 2:16:01]

### Tagged union literals

The tag written in a tagged union literal has to be resolved during compilation, because that determines which value slot the compiler assigns. A tagged union literal that names a tag without a matching value slot in the declaration is rejected by the compiler. [@jblow-stream-2026-06-18-compilerrrrr-q8zrljzo1s0, 0:39:00] [@jblow-stream-2026-06-18-compilerrrrr-q8zrljzo1s0, 0:34:01]

## Compile-time values

With a union, the meaning of its contents can be unclear to the compiler when a compile-time value is moved into runtime storage. For a pointer held in a union returned by compile-time code, the compiler has to decide whether that pointer becomes a runtime pointer or the union contents remain a numeric value. [@raphael-luba-2026-05-14-jai-bindings-generator-episode-69-105, 0:37:11] [@raphael-luba-2026-05-14-jai-bindings-generator-episode-69-105, 0:36:04]
