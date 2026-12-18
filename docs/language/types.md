# Types

Built-in and user-defined types: integers, floats, bool, `any`, optional, aliases and `size_of`.

## Static typing

Constants, variables and expressions each carry a type, which is settled during compilation because Jai is statically typed. A value's type fixes how the value is represented and which operations can be applied to it. Type decisions are made at compile time, not at run time, and every type must be known at compile time. Jai has no type classes. [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:04:21] [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:01:50] [@jblow-stream-2019-01-29-libraries-discussion, 1:24:00] [@jblow-stream-2025-02-25-compiler-work-cool-inline-assembly-feature-bumxq9akfg, 0:48:57] [@jblow-stream-2019-01-29-compiler-debugging, 0:12:13]

## Types as values

Every type has the type `type`, and `type` itself has the type `type`. Types are first-class values that can be passed by value, including anonymous struct and enum types. Arrays may contain types, and a type such as `s32` can be stored in a variable. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:31:25] [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:31:11] [@jblow-stream-2019-01-29-compiler-progress-report-demo, 0:55:42] [@valigo-2025-02-28-bootstrapping-my-jai-opengl-loader, 1:33:01] [@valigo-2025-02-28-bootstrapping-my-jai-opengl-loader, 1:33:11]

## Types at run time

A type can be used both at compile time and at run time. At run time, a type value is an integer that identifies one of the compiler's types. Types can be inspected at run time as well as at compile time, and no new types come into existence while the program runs. [@jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking, 3:30:52] [@jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking, 3:32:54] [@reddit-2021-03-29-soa-memory-layout-still-focus-jai-gsqmqbi] [@jblow-clips-2026-10-19-why-cs-typedef-makes-parsing-harder, 0:06:30]

## Literals

Literals have sensible default types. A non-constant literal is allowed only at imperative scope. [@jblow-stream-2024-10-05-vrholio, 1:35:53] [@jblow-stream-2023-08-23-compiler-short-stream, 0:18:17]

## Type definitions

Types are symbols, and the parser reads them as expressions. The compiler can tell from an expression's position that it names a type, even when that type's definition has not yet been processed. A procedure type may be preceded by `#type`, which marks the expression as a type and not a function pointer. [@jblow-2015-04-09-rewriting-dependency-system, 0:40:17] [@wookash-podcast-2026-01-24-jonathan-blow-sips-golden-monkey-talks, 2:14:31] [@reddit-2022-09-30-questions-about-jai-pt-3-iqitir7]

### Named definitions

A type definition places `::` between the name and the type it names. The example below shows `Pid` defined as `u32`. [@jblow-2018-07-29-game-engine-programming-undo-system-improvements, 1:43:32]

```jai
Pid :: u32;
```

### Struct types

A struct type is declared as `struct` followed by a body in braces that contains its members. The example below shows `Lily_Move_Info` declared with a pointer member `lily` and a `Vector3` member `target_position`. [@jblow-stream-2025-09-29-kick-out-jams, 0:12:45]

```jai
Lily_Move_Info :: struct {
    lily: *Lily;
    target_position: Vector3;
}
```

### Anonymous types

Any type may be anonymous, so a type does not need a name. Built-in types are not restricted to structs: procedures, integers, floats, arrays and pointers are also built-in types. [@jblow-stream-2021-03-21-compiler-attacc-bacc-end-2, 0:00:27] [@jblow-stream-2021-05-08-how-make-gems-hover-stuff, 1:44:11]

## Declarations

The type position of a declaration expects a constant type. A variable declared from an instance of a struct takes that struct's type. A type may be computed during compilation, and a variable can then be declared with it. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 0:51:47] [@jblow-stream-2019-09-04-compiler-cleanups-restructurings, 1:35:31] [@jblow-stream-2021-09-20-value-4, 1:29:33]

## Type identity and aliases

Type checking compares types themselves, not the names attached to them. The language has no nominal typing rule, so a shared name never makes two types equal. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 1:56:07] [@jblow-stream-2021-12-10-documenting-continued, 2:57:50]

Type aliases that reach the same underlying type form no separate type during type checking. `S64` is the type that `int` abbreviates. The example below binds `Foo` to `int`, so `Foo` names that type. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 2:22:20] [@jblow-stream-2020-06-22-programming-discussion-making-programming, 4:43:59] [@handmade-deciding-upon-odins-general-declaration-syntax-hmn-02]

```jai
Foo :: int;
```

## Distinct types

A type declared with `#type, distinct` is separate from the type it is based on. Numeric literals convert implicitly to such a type, but a value of it does not convert implicitly to or from `u32`. The example below declares `Handle` as a distinct `u32` and assigns the literal `5` to a variable of that type. [@jblow-stream-2021-11-27-blast-processing, 1:40:42]

```jai
Handle :: #type, distinct u32;
a: Handle = 5;
```

Built-in math operators accept integer literals alongside a distinct integer without a cast. A value that is not a literal does not convert implicitly to a distinct type such as `Handle`, so an explicit cast is required. The example below shows an explicit cast of `b` to `Handle`. [@jblow-stream-2021-11-27-blast-processing, 1:40:42]

```jai
a = cast(Handle) b;
```

## Implicit conversions

`Velocity3` and `Position3` each convert implicitly to `Vector3`, but neither converts implicitly to the other. `Fully_Pathed` converts implicitly to `Filename`, which converts implicitly to `string`. A value of type `Fully_Pathed` cannot be created by casting the integer `3`. The example below shows `Fully_Pathed` declared with `isa` as a type based on `Filename`. [@jblow-stream-2021-11-27-blast-processing, 1:40:42] [@jblow-stream-2021-11-27-blast-processing, 0:02:02]

```jai
Fully_Pathed :: #type, isa Filename;
```

A cast to `Filename` applied to a string literal creates a `Filename` value. The example below shows the string literal `"*/cake"` cast to `Filename` and bound to `name`. [@jblow-stream-2021-11-27-blast-processing, 0:02:02]

```jai
name := cast(Filename) "*/cake";
```

## Integers

Operands of different integer types may be combined. Integer types widen automatically. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:29:35] [@reddit-2025-05-19-why-dont-jai-users-share-their-mt38mp3]

Integer division truncates its result. The minus operator is strict about signedness mismatches between its operands. A value of an unsigned type is never less than zero. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:29:05] [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line-twqxtf7vfzk, 1:49:50] [@jblow-stream-2025-03-28-late-night-overhead-map-club, 1:05:00]

Arithmetic overflow checks are enabled, and they can be triggered during compile-time execution. The language specifies which integer operations may wrap; wrapping in those operations is not undefined behavior. [@jblow-stream-2023-09-16-nightpiler, 1:31:03] [@jblow-stream-2023-09-01-morning-compiler, 0:39:56] [@x-2023-08-26-1695482639350907300]

## Floating-point numbers

Float constants are written without an `F` suffix. Integer and floating-point types cannot be mixed. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 1:54:36] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:29:35]

A variable, parameter or member declared from an untyped float constant (`x := 1.0;`) is a `float32`. A constant declaration (`X :: 1.0;`) stays untyped and keeps `float64` precision, and a declared type wins. See [untyped float constants](../extensions/float-locals.md).

A `0h` bit pattern is not an untyped constant: its digit count gives its type and its bits are kept exactly. 4 digits are a `float16`, 8 a `float32`, 16 a `float64` and 32 a `float128`, so `x := 0h3FF0_0000_0000_0000;` is a `float64`. Other digit counts are an error.

```jai
x := 1.0;           // float32
X :: 0.1;           // untyped: cast(float64) X == 0.1
y: float64 = 1.0;   // float64
```

## Booleans

Boolean AND yields true solely if both operands hold true. Boolean OR yields false solely if both operands are false. Boolean negation flips the value: true becomes false, and false becomes true. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:05:11] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:05:16] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:05:01]

Booleans and integers cannot be added together. The compiler rejects `signed` when it is applied to `bool`. A `bool` cannot be initialized directly from the integer literal `0`. The example below shows that rejected initialization. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 1:43:24] [@jblow-stream-2021-03-25-crank-session-lets-make-bytecode-debugger, 2:22:47] [@reddit-2024-02-20-can-booleans-be-declared-as-0-krc9zlx]

```jai
value : bool = 0;
```

## any

A value whose type is unknown until run time can be stored in `any`. A single `any` can hold a string as well as values of other types. Its type information is stored in `any.type`, and the address of its value is stored in `any.value_pointer`. [@jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info, 0:24:54] [@tsoding-daily-2026-06-11-stealing-ideas-from-nixos, 0:10:22] [@tsoding-daily-2026-06-11-stealing-ideas-from-nixos, 0:11:46] [@jblow-2015-05-08-replacing-printf-part-3, 1:39:35]

The compiler treats `any` as a struct with special handling. Any value converts implicitly to `any`, and the first field holds a pointer to type information while the second is an untyped pointer to the data. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 0:50:50] [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:12:48] [@jblow-2015-02-12-demo-run-time-compile-time-type, 0:12:34]

A procedure parameter of type `any` does not make the procedure polymorphic. The argument is passed as two pointers, one to the data and one to the type information. Code can also construct a pointer to type information and fill it in, even when it matches no type the program knows. [@jblow-2017-07-23-demo-implicit-polymorphism-stronger-type-info, 0:20:49] [@jblow-2022-12-21-programming-language-q-december-2022, 0:23:26]

In embedded builds without run-time type information, the type information carried by an `any` argument is opaque. Its contents do not disclose which struct it describes or what members that struct has. [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:54:10]

## optional

`optional` is not predefined: naming it without a declaration is an unknown identifier. A program can write such a helper itself; given a `Code` argument, it produces a result whose type is the type of that argument. The example below shows the signature of `optional`, whose result type is `code.type`. [@reddit-2026-07-20-optional-chaining-jai-1v1ljmd]

```jai
optional :: ($code: Code) -> code.type
```

If the receiver or a member along the access chain is a null pointer, the result is a zeroed value whose type matches the last member. The example below applies `optional` to the access chain `person.address.country.name`. [@reddit-2026-07-20-optional-chaining-jai-1v1ljmd]

```jai
optional(person.address.country.name)
```

## size_of

The operand of `size_of` must be a type. Element types have a size fixed at compile time, and that size is used when an element's address is computed. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 2:25:36] [@jblow-stream-2020-12-04-debug-then-maybe-lets-documenting-then, 1:01:20]
