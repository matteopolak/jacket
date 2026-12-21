# Keyword index

Every keyword of the language and the section that defines it.

| Keyword | Summary | Defined in |
| --- | --- | --- |
| [`assert`](statements/control-flow.md#assert) | `assert` is declared by the `Basic` module as a macro (`#expand`), so it can take an optional message and format arguments, and it records the caller's location. | [Control flow: assert](statements/control-flow.md#assert) |
| [`break`](statements/control-flow.md#break-and-continue) | A `break` is valid only within a loop. | [Control flow: break and continue](statements/control-flow.md#break-and-continue) |
| [`case`](statements/control-flow.md#switch) | A `case` clause consists of the keyword `case` and a value. | [Control flow: switch](statements/control-flow.md#switch) |
| [`cast`](types/casts.md#cast-syntax) | An expression is cast with the form `cast(DestinationType, expression)`. | [Casts and conversions: Cast syntax](types/casts.md#cast-syntax) |
| [`code_of`](macros/code-values.md#compile-time-access) | After parsing and typechecking, the compiler makes code visible to the user, who may inspect or alter it during compilation. | [Code values and #code: Compile-time access](macros/code-values.md#compile-time-access) |
| [`context`](memory/context.md#the-context-keyword) | `context` is a keyword that denotes the global data record and cannot be used as an ordinary identifier. | [The context: The context keyword](memory/context.md#the-context-keyword) |
| [`continue`](statements/control-flow.md#break-and-continue) | A `break` is valid only within a loop. | [Control flow: break and continue](statements/control-flow.md#break-and-continue) |
| [`defer`](statements/defer.md#syntax) | The `defer` keyword is followed by one statement, which does not run where it is written. | [defer: Syntax](statements/defer.md#syntax) |
| [`delete`](structs/constructors.md#delete) | `delete` is polymorphic and can run on any type. | [Constructors and destructors: delete](structs/constructors.md#delete) |
| [`else`](statements/control-flow.md#if-statements) | An `if` condition does not need parentheses. | [Control flow: if statements](statements/control-flow.md#if-statements) |
| [`enum`](types/enums.md#form-and-members) | An enum takes the form of a name, `::`, the keyword `enum`, and a braced list of members. | [Enums: Form and members](types/enums.md#form-and-members) |
| [`enum_flags`](types/enums.md#flag-declaration) | An enum declared with `enum_flags` is a flags enum, and its members can be joined with the bitwise OR operator. | [Enums: Flag declaration](types/enums.md#flag-declaration) |
| [`false`](types/types.md#booleans) | The compiler rejects `signed` combined with type `bool`. | [Types: Booleans](types/types.md#booleans) |
| [`for`](statements/for-loops.md#loop-form) | A `for` loop header may be written without parentheses. | [for loops and for_expansion: Loop form](statements/for-loops.md#loop-form) |
| [`goto`](statements/control-flow.md#goto) | The language has no `goto` statement. | [Control flow: goto](statements/control-flow.md#goto) |
| [`if`](statements/control-flow.md#if-statements) | An `if` condition does not need parentheses. | [Control flow: if statements](statements/control-flow.md#if-statements) |
| [`ifx`](statements/control-flow.md#ifx) | `ifx` is the expression form of a conditional, and it works like a ternary operator. | [Control flow: ifx](statements/control-flow.md#ifx) |
| [`initializer_of`](basics/initialization.md#initializers) | `initializer_of` is a compiler query kind, and the compiler creates each such query on the fly instead of finding it declared in a source file. | [Initialization: Initializers](basics/initialization.md#initializers) |
| [`inline`](procedures/inlining.md#declaring-inline-procedures) | A procedure is declared inline by writing `inline` after `::` in its declaration, so the keyword sits between the procedure name and its parameter list. | [Inlining: Declaring inline procedures](procedures/inlining.md#declaring-inline-procedures) |
| [`is_constant`](basics/constants.md#is_constant) | The built-in `is_constant(expression)` yields true when an expression is a compile-time constant and false for a value that is not one. | [Constants: is_constant](basics/constants.md#is_constant) |
| [`it`](statements/for-loops.md#names-and-direction) | The name `it` denotes the current iterator object within a loop. | [for loops and for_expansion: Names and direction](statements/for-loops.md#names-and-direction) |
| [`it_index`](statements/for-expansion.md#named-iteration-variables) | A for expansion renames declarations named `it` or `it_index` so that they correspond to the loop variables. | [for_expansion and iterator macros: Named iteration variables](statements/for-expansion.md#named-iteration-variables) |
| [`new`](memory/allocators.md) | Allocators, `new`, `alloc`, heap and temporary storage. | [Allocators and temporary storage](memory/allocators.md) |
| [`no_inline`](procedures/inlining.md#suppressing-inlining) | In a declaration, `no_inline` appears after `::` and before the parameter list, and the procedure it declares is not inlined. | [Inlining: Suppressing inlining](procedures/inlining.md#suppressing-inlining) |
| [`null`](types/pointers.md#null) | A struct declared without a value gives each of its pointer members the value null. | [Pointers: Null](types/pointers.md#null) |
| [`operator`](expressions/operator-overloading.md#declaring-an-overload) | An overload begins with `operator`, followed by the operator itself (`operator +`, `operator []`, `operator +=`); the rest is written like a procedure: a parameter list and a result type. | [Operator overloading: Declaring an overload](expressions/operator-overloading.md#declaring-an-overload) |
| [`or_else`](expressions/or-operators.md#or_else) | The `or_else` behaviour is implemented as a macro in user code. | [or_else and or_return: or_else](expressions/or-operators.md#or_else) |
| [`or_return`](expressions/or-operators.md#or_return) | `or_return` is a metaprogram that wraps procedure calls and processes the values they return. | [or_else and or_return: or_return](expressions/or-operators.md#or_return) |
| [`push_context`](memory/context.md#pushing-a-context) | `push_context` makes the given context current. | [The context: Pushing a context](memory/context.md#pushing-a-context) |
| [`remove`](statements/for-expansion.md#loop-controls) | Code in a `for_expansion` that contains no loop and does not map the loop controls can cause an infinite loop. | [for_expansion and iterator macros: Loop controls](statements/for-expansion.md#loop-controls) |
| [`return`](procedures/returns.md#return-statements) | A `return` with no expression ends the enclosing procedure. | [Return values: Return statements](procedures/returns.md#return-statements) |
| [`size_of`](types/types.md#built-in-types) | Structs are not the only kind of type, since integers, floating-point numbers, procedures, arrays and pointers are types too. | [Types: Built-in types](types/types.md#built-in-types) |
| [`struct`](structs/structs.md#declaration) | A struct type is introduced by a name, then `::`, then the keyword `struct`, followed by a braced body that holds the members. | [Structs: Declaration](structs/structs.md#declaration) |
| [`switch`](statements/control-flow.md#switch) | A `case` clause consists of the keyword `case` and a value. | [Control flow: switch](statements/control-flow.md#switch) |
| [`then`](statements/control-flow.md#if-statements) | An `if` condition does not need parentheses. | [Control flow: if statements](statements/control-flow.md#if-statements) |
| [`true`](types/types.md#booleans) | The compiler rejects `signed` combined with type `bool`. | [Types: Booleans](types/types.md#booleans) |
| [`type_of`](types/type-info.md#type_of) | `type_of` gives the type of a value. | [Type information and reflection: type_of](types/type-info.md#type_of) |
| [`union`](types/unions.md#declaration) | A union is declared with the keyword `union` where a struct declaration would use `struct`. | [Unions and tagged unions: Declaration](types/unions.md#declaration) |
| [`using`](basics/using.md#statements) | Inside a procedure body, `using` can begin a statement. | [using: Statements](basics/using.md#statements) |
| [`while`](statements/control-flow.md#while-loops) | A `while` condition may be a declaration, and the loop continues as long as the initializer yields a value, including integer results instead of booleans. | [Control flow: while loops](statements/control-flow.md#while-loops) |
| [`xx`](types/casts.md#auto-casts) | The auto cast is written `xx expression`, and the compiler infers its destination type. | [Casts and conversions: Auto casts](types/casts.md#auto-casts) |
