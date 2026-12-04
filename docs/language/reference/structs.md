# Structs, enums and unions

Struct, enum and union declarations, literals, member access, initialization, flags and bitfields.

## Struct declarations

A named struct is declared with the form `Name :: struct { ... }`. [@community-videos-6, 5:28:37]

A struct can contain other structs and can define default values for its elements. [@stream-archives-66, 1:28:21] [@stream-archives-66, 1:28:24]

Each struct is a distinct type, even when two structs have similar names or fields. [@jblow-streams-9, 0:26:43]

A struct can declare multiple fields of the same type in one declaration using commas. [@jblow-talks-3, 3:33:00]

A struct cannot contain itself by value because that would give it infinite size. [@stream-archives-22, 1:22:56]

A struct declaration can use an `if` branch to conditionally add or remove members. [@hn-12]

A struct body can contain assignments that set values without declaring new members. [@jblow-streams-7, 0:35:53]

## Initialization

Structs can be initialized with positional values using `.{ ... }` syntax. [@reddit-69]

Structs have default values, so every field does not need to be assigned explicitly. [@stream-archives-1, 1:58:18]

Struct values marked uninitialized are not initialized by default. [@stream-archives-12, 2:12:58]

A typed struct literal uses the form `Type.{...}`. [@community-videos-2, 3:26:57]

A struct literal needs its type specified somewhere because its contents may not identify the intended type. [@stream-archives-18, 0:41:39]

## Members and layout

Accessing a member that is not defined on a struct type produces a compiler error. [@jblow-talks-3, 0:01:41]

A `using` inside a struct can refer to a substruct or a function. [@stream-archives-89, 0:49:50]

The `as` form is valid only on struct member declarations. [@stream-archives-22, 1:53:24]

`#place` can place a struct field at a specified storage location. [@jblow-talks-3, 3:33:05]

Struct members can be accessed by index for backward-compatible loading. [@x-2]

Compiler directives can manually control struct padding and alignment. [@stream-archives-66, 1:31:14]

## Enums

An identifier inside an enum block becomes a constant declaration. [@stream-archives-5, 3:47:01]

When the context identifies the enum type, an enum member can be written with a leading dot and without the enum type name. [@stream-archives-94, 1:43:08]

An enum value can be a value that is not defined for that enum. [@stream-archives-18, 0:53:31]

A flags enum is declared with the form `Name :: enum_flags Underlying_Type { ... }`. [@community-videos-6, 5:28:50]

## Unions

A union initializer list must contain one member, and that member initializes the union’s first member. [@stream-archives-33, 0:20:13]
