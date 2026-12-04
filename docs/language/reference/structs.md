# Structs, enums and unions

Struct, enum and union declarations, literals, member access, initialization, flags and bitfields.

## Struct declarations

A named struct is declared with the form `Name :: struct { ... }`. [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 5:28:37]

A struct can contain other structs and can define default values for its elements. [@jblow-stream-2020-06-22-compiler-lets-documenting, 1:28:21] [@jblow-stream-2020-06-22-compiler-lets-documenting, 1:28:24]

Each struct is a distinct type, even when two structs have similar names or fields. [@jblow-2018-05-29-scope-speedup-part-3, 0:26:43]

A struct can declare multiple fields of the same type in one declaration using commas. [@jblow-2023-05-15-treemap-viewer-part-3, 3:33:00]

A struct cannot contain itself by value because that would give it infinite size. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club-f3d2jnadrso, 1:22:56]

A struct declaration can use an `if` branch to conditionally add or remove members. [@hn-2023-09-03-focus-simple-fast-text-editor-written-37368898]

A struct body can contain assignments that set values without declaring new members. [@jblow-2019-08-13-refactoring-portions-code-generator, 0:35:53]

## Initialization

Structs can be initialized with positional values using `.{ ... }` syntax. [@reddit-2025-05-19-why-dont-jai-users-share-their-mt38mp3]

Structs have default values, so every field does not need to be assigned explicitly. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:58:18]

Struct values marked uninitialized are not initialized by default. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 2:12:58]

A typed struct literal uses the form `Type.{...}`. [@valigo-2025-02-03-jai-programming-hunting-bugs-my-gaming, 3:26:57]

A struct literal needs its type specified somewhere because its contents may not identify the intended type. [@jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals, 0:41:39]

## Members and layout

Accessing a member that is not defined on a struct type produces a compiler error. [@jblow-2023-05-15-treemap-viewer-part-3, 0:01:41]

A `using` inside a struct can refer to a substruct or a function. [@jblow-stream-2019-09-04-compiler-factor-name-link-apart-from, 0:49:50]

The `as` form is valid only on struct member declarations. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club-f3d2jnadrso, 1:53:24]

`#place` can place a struct field at a specified storage location. [@jblow-2023-05-15-treemap-viewer-part-3, 3:33:05]

Struct members can be accessed by index for backward-compatible loading. [@x-2019-11-04-1191276319297830913]

Compiler directives can manually control struct padding and alignment. [@jblow-stream-2020-06-22-compiler-lets-documenting, 1:31:14]

## Enums

An identifier inside an enum block becomes a constant declaration. [@jblow-stream-2019-09-04-compiler-big-structural-changes, 3:47:01]

When the context identifies the enum type, an enum member can be written with a leading dot and without the enum type name. [@jblow-stream-2021-03-29-compiler-thread-stuff, 1:43:08]

An enum value can be a value that is not defined for that enum. [@jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals, 0:53:31]

A flags enum is declared with the form `Name :: enum_flags Underlying_Type { ... }`. [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 5:28:50]

## Unions

A union initializer list must contain one member, and that member initializes the union’s first member. [@jblow-stream-2020-07-23-compiler-working-stuff, 0:20:13]
