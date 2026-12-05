# Struct literals and initialization

Struct and array literals, initializers and default values.

## Struct literals

### Syntax

A typed struct literal is written as the type name, a dot, and braces, as in the example below. [@valigo-2025-02-03-jai-programming-hunting-bugs-my-gaming, 3:26:57]

```jai
KEYBDINPUT.{0, cast(u16)bind_scan, flags, 0, null}
```

If the declaration already fixes the type, the leading dot is dropped and the literal is written `{ ... }`. [@corpus-commits-2026-12-04-3-remove-extra-dot-syntax-dbechrd-jai]

The dotless brace form is also accepted on the right of an assignment, in nested member initializers, and as an array element. [@corpus-commits-2026-12-04-3-remove-extra-dot-syntax-dbechrd-jai]

A dot followed by a brace begins a struct literal, not the dot operator. [@jblow-2024-01-26-discussion-casey-muratori-about-how-easy, 2:26:24]

### Field names and member order

Fields can be named in a struct literal, and the named values may come in any order. [@jblow-2024-01-26-discussion-casey-muratori-about-how-easy, 2:25:31]

Inside a literal, a field is set by putting a dot before its name and giving it a value. [@andreherman-2026-11-18-pong-from-scratch-jai-1, 0:45:40]

Member names may be omitted, in which case the values fill the members in member order, as in the example below. [@jblow-stream-2025-03-19-macrodata-refinement, 0:22:57]

```jai
a := Vector3.{1, 2, 3};
```

A literal may set only selected members, and each value is stored in the slot of its own member. [@jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals, 0:04:55]

Member naming in struct literals is stricter than parameter naming in procedures. [@jblow-stream-2026-06-18-compilerrrrr, 0:04:28]

A struct literal written after a struct type name yields a value copy of that type, with the fields set from the supplied values. [@jblow-2024-01-26-discussion-casey-muratori-about-how-easy, 2:25:23]

A field of struct type can be initialized by a nested struct literal. [@andreherman-2026-11-18-pong-from-scratch-jai-1, 0:46:00]

### Typing from context

A struct literal passed as a procedure argument can omit its type, and the compiler may try it against overloaded procedures. [@jblow-stream-2025-02-26-delivering-value-people, 2:17:41]

Struct literal syntax does not decide from context whether a literal is for `v2` or `v3`. [@jblow-stream-2021-08-04-harvey-dent-can-we-trust-him, 1:03:05]

A struct literal written as `.{}` does not create a scope. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 2:31:33]

### Constant and nonconstant literals

When every value in a struct literal is constant, the literal is a compile-time constant. [@jblow-stream-2025-03-19-macrodata-refinement, 0:22:56]

A struct literal with a nonconstant member can be used only in imperative scopes. [@jblow-stream-2025-03-19-macrodata-refinement, 0:22:57]

The expression before the brace has to be a constant expression that names a type, and the fields of that type must be known at compile time. [@jblow-2024-01-26-discussion-casey-muratori-about-how-easy, 2:25:43]

An unbound struct literal occupies read-only storage reserved for struct literals, rather than storage allocated for a named value. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 3:29:59]

Writing to that read-only storage can crash the program. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 3:30:31]

## Array literals

### Syntax

An untyped array literal is written `[a, b, c]` with no leading dot. [@corpus-commits-2026-12-01-array-syntax-yanchith-editor]

An untyped array literal can be a return value, or be passed as a procedure argument or a list argument. [@corpus-commits-2026-12-01-array-syntax-yanchith-editor]

An untyped array literal can initialize a typed constant. [@corpus-commits-2026-12-01-array-syntax-yanchith-editor]

A typed array literal keeps its type prefix, and a struct literal inside it omits the dot. [@corpus-commits-2026-12-04-3-remove-extra-dot-syntax-dbechrd-jai]

An array literal inside a typed struct literal is written without the dot. [@corpus-commits-2026-12-01-array-syntax-yanchith-editor]

### Type checking and constness

The elements of an array literal are type-checked to establish the type of the literal. [@jblow-stream-2023-08-23-compiler-short-stream, 0:17:49]

Array literals are type-checked when the compiler decides whether two types match. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 1:07:30]

The elements of an array literal are constants, and each one must have the element type of the array. [@reddit-2023-02-10-transcript-december-2022-qa-j7yhgr7]

Array literals are flat and do not permit arbitrary recursion into a tree. [@reddit-2023-02-10-transcript-december-2022-qa-j7yhgr7]

A literal beginning with a procedure type is parsed as an array literal. [@jblow-stream-2022-01-01-making-value-people, 3:10:40]

### Overloads and resolution

With overloads that accept arrays, the literal's type may not distinguish them, and an explicit array type may then be required. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 2:24:11]

An array literal or a struct literal can stay unresolved pending type binding. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 2:42:50]

## Defaults and initializers

### Default values

Each argument of a struct may be given a default value. [@jblow-stream-2021-12-10-documenting-continued, 0:54:14]

The default values of a struct may mix `true` and `false`. [@jblow-stream-2022-11-02-lets-write-some-silly-obvious-documentation, 1:00:03]

Structs with different default values are different types. [@jblow-stream-2021-11-22-if-jackass-jtf41bsqmue, 1:30:32]

A struct field's default value can be given with `:=`, as in the declaration below. [@jblow-stream-2024-09-30-overhead-mappy, 0:25:04]

```jai
state := Fog_Of_War_Region_State.FILLED;
```

Values given in a struct declaration serve as its initial values, so no separate initialization is needed. [@andreherman-2026-12-02-space-invaders-from-scratch-sprite-system, 0:45:10]

When a struct is initialized, its generated initializer assigns the default field values automatically. [@valigo-2025-01-17-releasing-else-return-macros-today, 2:14:36] [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 1:16:25]

Pointers are dereferenced automatically inside default initializers. [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:03:35]

### Initializers

The values in the struct declaration, constants included, are applied by the struct's initializer. [@jblow-2017-07-10-constructors-destructors, 0:16:50]

A struct initializer cannot contain an arbitrary expression or produce non-constant values. [@jblow-2019-08-13-refactoring-portions-code-generator, 0:29:32] [@jblow-stream-2023-08-23-compiler-short-stream, 1:10:49]

A type initializer is data that can be produced as a copy from static memory, not by running arbitrary code. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 2:04:36]

Because a struct's initializer holds constant values, the struct has a default without every field being assigned by hand. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:58:18]

The initializer of a string declaration accepts a constant, and runtime code is not allowed in it. [@jblow-2019-08-13-refactoring-portions-code-generator, 0:29:44]

Initializing a struct with `dummy` gives it the struct's default values. [@jblow-stream-2020-07-23-programming-ocean-antics, 3:30:46]

For a struct whose members are all zero, the compiler reports no initializer, and requesting one yields `null`. [@jblow-2017-07-10-constructors-destructors, 0:22:12]

Clearing a whole struct and then setting only some of its members is allowed. [@jblow-stream-2021-03-24-making-gains-2, 3:32:19]

### Declarations with `:=`

A declaration written with `:=` takes its type from its initializer, as in the declaration below. [@jblow-2020-04-13-discussion-puzzle-game-movement-systems-sean, 2:18:50]

```jai
duration := -1.0;
```

In `while y := f(x)`, the value of `f(x)` is stored in `y` and is not tested as a boolean. [@jblow-stream-2022-08-03-counter-strike-watch-party, 1:48:48]

At file scope, a declaration cannot have a procedural initializer. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:20:26]

An anonymous struct literal exposes no type information to compile-time code. [@tsoding-daily-2026-11-14-webdev-jai, 0:17:38]

### Zeroed and uninitialized values

By default, a struct's memory is filled with zeros. [@valigo-2026-05-19-world-not-ready-jai, 0:30:26]

Values in a struct are initialized by default unless marked uninitialized. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 2:12:54]

A value declared with `---` is left uninitialized, as in the declaration below. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 2:12:58]

```jai
component: [2] float = ---;
```

## Errors

A struct literal that does not fit its expected type may produce no error, because the compiler cannot decide while type-checking the literal whether one should be reported. [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 0:06:08]

Non-constant array literals are unsupported, and no clear diagnostic is given for them. [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 1:47:34]

A literal with fewer elements than the array's required size is an error. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 3:03:56]
