# Symbol index

Punctuation and other symbols that are not operators, and the section that defines each.

| Symbol | Summary | Defined in |
| --- | --- | --- |
| [`[`](compile-time/directives.md#syntax) | A note is written as `@` followed by text, which is parsed as a string. | [Directives and notes: Syntax](compile-time/directives.md#syntax) |
| [`]`](compile-time/directives.md#syntax) | A note is written as `@` followed by text, which is parsed as a string. | [Directives and notes: Syntax](compile-time/directives.md#syntax) |
| [`*~`](types/pointers.md#declaration) | A relative pointer type uses the `*~` modifier, followed by the offset type and then the pointed-to type, as in `*~s16 s64`. | [Pointers: Declaration](types/pointers.md#declaration) |
| [`%%`](types/strings.md#format-strings-and-interpolation) | Format strings mark each value position with a bare `%`, and the C `%s` convention is not used. | [Strings: Format strings and interpolation](types/strings.md#format-strings-and-interpolation) |
| [`$`](polymorphism/polymorphic-types.md#polymorph-variables) | A name prefixed by `$` introduces a polymorph variable, and the `$` marker is accepted only inside a procedure's argument list. | [Polymorphic types and variables: Polymorph variables](polymorphism/polymorphic-types.md#polymorph-variables) |
| [`$$`](polymorphism/polymorphic-parameters.md#compile-time-parameters) | A `$` before a parameter name makes that parameter compile-time: the procedure bakes it in at compile time, and inside the body its value is a constant within the compile-time scope. | [Polymorphic parameters: Compile-time parameters](polymorphism/polymorphic-parameters.md#compile-time-parameters) |
| [`::`](basics/constants.md#declaration-syntax) | A declaration written with `::` defines a named constant, and it stays constant when its value refers to other declarations. | [Constants: Declaration syntax](basics/constants.md#declaration-syntax) |
| [`:=`](basics/declarations.md#type-inference) | The `:=` form declares a variable and initializes it, and the variable's type is inferred from the initializer. | [Variable declarations: Type inference](basics/declarations.md#type-inference) |
| [`->`](procedures/procedure-declarations.md#declaration-syntax) | A procedure declaration begins with the procedure name, followed by `::` and a parameter list in parentheses. | [Procedure declarations and bodies: Declaration syntax](procedures/procedure-declarations.md#declaration-syntax) |
| [`---`](basics/initialization.md#uninitialized-declarations) | A declaration whose initializer is `---` is explicitly uninitialized. | [Initialization: Uninitialized declarations](basics/initialization.md#uninitialized-declarations) |
| [`@`](compile-time/directives.md#syntax) | A note is written as `@` followed by text, which is parsed as a string. | [Directives and notes: Syntax](compile-time/directives.md#syntax) |
| [`?`](foreign/intrinsics.md#operand-sizes) | Inside `#asm`, the `?` symbol refers to a higher-level identifier, and that identifier sets the size of an operand or operation. | [Intrinsics, atomics and assembly: Operand sizes](foreign/intrinsics.md#operand-sizes) |
| [`===`](foreign/intrinsics.md#arm64) | `#asm ARM64 { }` holds arm64 instructions under Arm's names, destination first. | [Intrinsics, atomics and assembly: arm64](foreign/intrinsics.md#arm64) |
