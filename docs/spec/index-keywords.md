# Keyword index

Every keyword of the language, with `it` and `it_index`, the names a `for` loop declares, and the section that defines each.

| Keyword | Summary | Defined in |
| --- | --- | --- |
| [`break`](statements/control-flow.md#break-and-continue) | `break` and `continue` are valid only inside a loop. | [Control flow: break and continue](statements/control-flow.md#break-and-continue) |
| [`case`](statements/control-flow.md#case) | `if x == { ... }` compares `x` with the value of each `case`. | [Control flow: case](statements/control-flow.md#case) |
| [`cast`](types/casts.md#explicit-casts) | A cast is written `cast(T) value`, with the destination type first; `cast(T, value)` is accepted too. | [Casts and conversions: Explicit casts](types/casts.md#explicit-casts) |
| [`code_of`](macros/code-values.md#compile-time-access) | `code_of` returns the code that matches its argument, with constants substituted. | [Code values and #code: Compile-time access](macros/code-values.md#compile-time-access) |
| [`context`](memory/context.md#the-context-keyword) | `context` is a keyword that denotes the current context and cannot be used as an ordinary identifier. | [The context: The context keyword](memory/context.md#the-context-keyword) |
| [`continue`](statements/control-flow.md#break-and-continue) | `continue` skips what remains of the current iteration and advances to the next one. | [Control flow: break and continue](statements/control-flow.md#break-and-continue) |
| [`defer`](statements/defer.md#syntax) | The `defer` keyword is followed by one statement, which does not run where it is written. | [defer: Syntax](statements/defer.md#syntax) |
| [`else`](statements/control-flow.md#if-statements) | An `if` that has neither a `then` body nor an `else` body is an error, so `if x;` is rejected and `{}` is the body that does nothing. | [Control flow: if statements](statements/control-flow.md#if-statements) |
| [`enum`](types/enums.md#form-and-members) | An enum takes the form of a name, `::`, the keyword `enum`, and a braced list of members, each written like a constant declaration and ended with a semicolon. | [Enums: Form and members](types/enums.md#form-and-members) |
| [`enum_flags`](types/enums.md#flag-declaration) | An enum declared with `enum_flags` is a flags enum, whose members can be joined with the bitwise OR operator. | [Enums: Flag declaration](types/enums.md#flag-declaration) |
| [`false`](types/types.md#booleans) | The `bool` values are `true` and `false`, and the operators `!`, `&&` and `\|\|` work on them. | [Types: Booleans](types/types.md#booleans) |
| [`for`](statements/for-loops.md#loop-form) | A `for` loop header may be written without parentheses. | [for loops: Loop form](statements/for-loops.md#loop-form) |
| [`if`](statements/control-flow.md#if-statements) | An `if` condition does not need parentheses. | [Control flow: if statements](statements/control-flow.md#if-statements) |
| [`ifx`](statements/control-flow.md#ifx) | `ifx` is the expression form, and it works like a ternary operator. | [Control flow: ifx](statements/control-flow.md#ifx) |
| [`initializer_of`](basics/declarations.md#initializers) | `initializer_of(T)` gives the procedure that sets a value of `T` to its defaults, taking a pointer to the value. | [Variable declarations: Initializers](basics/declarations.md#initializers) |
| [`inline`](procedures/inlining.md#declaring-inline-procedures) | A procedure is declared inline by writing `inline` after `::` in its declaration, so the keyword sits between the procedure name and its parameter list. | [Inlining: Declaring inline procedures](procedures/inlining.md#declaring-inline-procedures) |
| [`is_constant`](basics/constants.md#is_constant) | The built-in `is_constant(expression)` is true when the expression is a compile-time constant and false otherwise. | [Constants: is_constant](basics/constants.md#is_constant) |
| [`it`](statements/for-loops.md#names-and-direction) | `it` is the current element and `it_index` its index unless the loop names them, and an expansion provides both. | [for loops: Names and direction](statements/for-loops.md#names-and-direction) |
| [`it_index`](statements/for-expansion.md#named-iteration-variables) | An expansion declares `it` and `it_index` with a backtick, or binds them with `#scope_bind`, and a loop such as `for v, k: table` renames them to `v` and `k`. | [for_expansion and iterator macros: Named iteration variables](statements/for-expansion.md#named-iteration-variables) |
| [`no_inline`](procedures/inlining.md#suppressing-inlining) | The `no_inline` keyword written before a single call keeps that call from being inlined, while the procedure remains declared `inline` and its other calls are still inlined. | [Inlining: Suppressing inlining](procedures/inlining.md#suppressing-inlining) |
| [`null`](types/pointers.md#null) | Assigning `null` to a pointer replaces the address it held. | [Pointers: Null](types/pointers.md#null) |
| [`operator`](expressions/operator-overloading.md#declaring-an-overload) | An overload begins with `operator`, followed by the operator itself (`operator +`, `operator []`, `operator +=`), and the rest is written like a procedure: a parameter list and a result type. | [Operator overloading: Declaring an overload](expressions/operator-overloading.md#declaring-an-overload) |
| [`push_context`](memory/context.md#pushing-a-context) | `push_context` makes the given context current for the braces that follow, and when that scope closes, the prior context becomes current again. | [The context: Pushing a context](memory/context.md#pushing-a-context) |
| [`remove`](compile-time/directives-insert.md#loop-controls) | Inside a `for` expansion, the directive takes named arguments called `break`, `continue` and `remove`, and each replaces that loop control in the inserted code, as [for... | [#insert: Loop controls](compile-time/directives-insert.md#loop-controls) |
| [`return`](procedures/returns.md#return-statements) | A `return` with no expression ends the enclosing procedure. | [Return values: Return statements](procedures/returns.md#return-statements) |
| [`size_of`](types/types.md#built-in-types) | The operand of `size_of` is a type, so `size_of(x)` of a variable is an error. | [Types: Built-in types](types/types.md#built-in-types) |
| [`struct`](structs/structs.md#declaration) | A struct type is declared with a name, `::`, the keyword `struct` and a body in braces that holds the members. | [Structs: Declaration](structs/structs.md#declaration) |
| [`then`](statements/control-flow.md#if-statements) | The `then` keyword may introduce a single statement as the body of a condition. | [Control flow: if statements](statements/control-flow.md#if-statements) |
| [`true`](types/types.md#booleans) | The `bool` values are `true` and `false`, and the operators `!`, `&&` and `\|\|` work on them. | [Types: Booleans](types/types.md#booleans) |
| [`type_of`](types/type-info.md#type_of) | `type_of(x)` gives the type of a value. | [Type information and reflection: type_of](types/type-info.md#type_of) |
| [`union`](types/unions.md#declaration) | A union is declared with the keyword `union` where a struct declaration would use `struct`, at top level or inside a procedure. | [Unions and tagged unions: Declaration](types/unions.md#declaration) |
| [`using`](basics/using.md#statements) | A `using` statement inside a procedure body brings an operand's names into scope, so that they can be written without the operand as a prefix. | [using: Statements](basics/using.md#statements) |
| [`while`](statements/control-flow.md#while-loops) | A `while` condition may be a declaration, as in `while x := f(5)`. | [Control flow: while loops](statements/control-flow.md#while-loops) |
| [`xx`](types/casts.md#auto-casts) | The form `xx expression` is an auto cast: the compiler takes the destination type from the context. | [Casts and conversions: Auto casts](types/casts.md#auto-casts) |
