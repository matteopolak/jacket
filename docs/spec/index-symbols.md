# Symbol index

Punctuation and other symbols that are not operators, and the section that defines each.

| Symbol | Summary | Defined in |
| --- | --- | --- |
| [`[`](compile-time/directives.md#syntax) | A `(`, `[` or `{` inside the text starts a group that runs to its closing bracket, spaces included: `@note(hello world)` is one note with the text `note(hello world)`. | [Directives and notes: Syntax](compile-time/directives.md#syntax) |
| [`]`](compile-time/directives.md#syntax) | The text ends at whitespace, or at a `)`, `]` or `}` that closes no bracket the note opened, so `@hidden)` ends a parameter list. | [Directives and notes: Syntax](compile-time/directives.md#syntax) |
| [`*~`](types/pointers.md#declaration) | A relative pointer type uses the `*~` modifier, followed by the offset type and then the pointed-to type, as in `*~s16 s64`. | [Pointers: Declaration](types/pointers.md#declaration) |
| [`%%`](types/strings.md#format-strings-and-interpolation) | `%%` is two value positions, not an escape. | [Strings: Format strings and interpolation](types/strings.md#format-strings-and-interpolation) |
| [`$`](polymorphism/polymorphic-types.md#polymorph-variables) | A name prefixed by `$` introduces a polymorph variable, and the `$` marker is accepted only in a procedure or struct header. | [Polymorphic types and variables: Polymorph variables](polymorphism/polymorphic-types.md#polymorph-variables) |
| [`$$`](polymorphism/polymorphic-parameters.md#compile-time-parameters) | For a procedure argument, the `$` form marks it as constant, which is used when polymorphic procedures are generated, and `$$` bakes an argument when it is constant. | [Polymorphic parameters: Compile-time parameters](polymorphism/polymorphic-parameters.md#compile-time-parameters) |
| [`::`](basics/constants.md#declaration-syntax) | A `::` constant takes its type from its value, which may be a struct literal. | [Constants: Declaration syntax](basics/constants.md#declaration-syntax) |
| [`:=`](basics/declarations.md#type-inference) | The `:=` form declares a variable, initializes it and infers its type from the initializer. | [Variable declarations: Type inference](basics/declarations.md#type-inference) |
| [`->`](procedures/procedure-declarations.md#declaration-syntax) | A return type, when present, is written after `->` following the parameter list. | [Procedure declarations and bodies: Declaration syntax](procedures/procedure-declarations.md#declaration-syntax) |
| [`---`](basics/initialization.md#uninitialized-declarations) | A declaration whose initializer is `---` is explicitly uninitialized. | [Initialization: Uninitialized declarations](basics/initialization.md#uninitialized-declarations) |
| [`@`](compile-time/directives.md#syntax) | A note is written as `@` followed by text, which is parsed as a string. | [Directives and notes: Syntax](compile-time/directives.md#syntax) |
| [`?`](foreign/intrinsics.md#operand-sizes) | Inside `#asm`, a `?` after a mnemonic sets the size of the operation from a value outside the block, as in `popcnt?T`. | [Intrinsics, atomics and assembly: Operand sizes](foreign/intrinsics.md#operand-sizes) |
| [`===`](extensions/intrinsics-extensions.md#arm64-blocks) | `===` is not accepted. | [Intrinsics and assembly extensions: arm64 blocks](extensions/intrinsics-extensions.md#arm64-blocks) |
