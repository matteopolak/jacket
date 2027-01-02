# Metaprogram extensions

How `jaic` starts a build, runs plugins, orders its messages, fills syntax nodes, reads quotes in notes, treats unknown `#compiler` procedures and debugs compile-time code.

Extends [The metaprogram](../compile-time/metaprogram.md), [Compiler messages](../compile-time/messages.md), [Directives and notes](../compile-time/directives.md), [Compilation model and the default metaprogram](../compile-time/compilation-model.md), [Compile-time procedures](../compile-time/compile-time-procedures.md), [Code values](../macros/code-values.md) and [Plugins and test runners](../compile-time/plugins.md).

## No default metaprogram

`jaic` reads the command-line options itself and compiles a source file with no metaprogram in between. A build file is compiled like any other source file, and `+Name` adds a plugin to the build. The `Default_Metaprogram` module holds a metaprogram, run by its `build` procedure, that compiles a program from command-line options and plugins.

## Node ranges and types

What the fields of a syntax node hold where no public source says. These are `jaic`'s choices and may change; [Node locations](../macros/syntax-trees.md#node-locations) has the parts public code relies on.

- A node's range leaves out the parentheses written around it. The expression around it covers them, so `(a + 2) * (a - 3)` runs from the first `(` to the last `)`, and its operands are `a + 2` and `a - 3`.
- A statement's range leaves out its `;`, for every kind of statement.
- An enum member's declaration runs from its name to the end of its value.
- A `name = value` member of a struct literal runs from the name to the end of the value.
- An enum node starts at the word `enum`, as a struct node starts at `struct`, and ends after its `}`. Notes written after it are outside the range, and outside the range of the declaration that names the struct or enum.
- The block of an `#if` branch runs from its `{` to after its `}`. A branch written without braces has a block with the range of its one statement.
- A procedure with a `$$` parameter is reported as polymorphic (`Code_Procedure_Header.procedure_flags`), like one with a `$` parameter.
- The type node of a variadic parameter, as in `values: ..int`, starts at the `..`.
- A literal has the type it ends up with where it is used: `x := 9.5` and the default of `by := 9.5` give `float32`, and a constant with no other type gives `float64`.
- The block of every statement that holds one, `defer` and `push_context` included, has that statement in `owning_statement`. A struct's block has `belongs_to_struct` instead, and a null `owning_statement`.
- `Code_Procedure_Header.constants_block` of an instance of a polymorphic procedure declares each constant the instance binds. A constant that a `$` or `$$` parameter binds is declared over that whole parameter. A number, string or `bool` is a literal, and a type is a type instantiation whose `result` is the type. The field is null for other procedures.
- The node of a spread argument, `..a`, has the type of `a`. The slice the parameter receives is the type of the argument in `arguments_sorted`.

## Record members

No public source says what these hold; this is `jaic`'s choice and may change.

- `Code_Directive_Exists.sync_expression` is the second argument of `#exists(query, other)`; null without one.
- `Code_Struct.constants_block` declares the constants among the struct's members (`::`, nested types included). They are the same records as in `block`. It is null for a struct with none.
- `Code_Type_Instantiation.must_implement` of `$T/Base` or `$T/interface Base` is the node of `Base`, and the second form sets `.INTERFACE` in `inst_flags`.
- `Code_For.want_replacement_for_expansion` is the name, or `.` path, written as `for :name`.
- `Code_For.macro_expansion_procedure_call` of a loop that runs a `for_expansion` is the call it stands for. Its `arguments_sorted` are what is iterated, the loop body as `#code` and the `For_Flags` value. Its `macro_expansion_block` first declares the parameters, each set to what it receives, and then holds the macro's statements. It is null for a loop over an array or a range, and in code nothing checked. Printing the loop writes it as it was written, without the expansion.

`using,no_parameters x;` brings in every member of the struct `x` except its parameters, and `using,no_parameters m: T;` does the same for a member or a local. It is an error on anything but a struct. Its `Code_Using` has `no_parameters` set and `filter_type` `.NONE`.

## Quotes in notes

No public source states the rules in this section. They are `jaic`'s choice and may change; [Notes](../compile-time/directives.md#notes) has the rest of a note's syntax.

- Quoted text in a note is read as in a string literal: a backslash keeps the next byte from ending it, and `)`, `]` and `}` inside it close nothing.
- The note's text is what is written, quotes and backslashes included. A program that reads the quoted text resolves its escapes itself.
- A quote closes before the note ends. Outside brackets a note ends at whitespace, so `@help"two words"` is an error; inside brackets the quote closes on its line.
- A note written as one string, `@"text"`, is read as a string literal, and its text is the string's value.

## Empty code and blocks

`#code,null` is the empty code, and a `Code` variable that was never set holds it too. As a condition it is false, at run time and in `#if`; `#code null`, which holds the expression `null`, is true.

A `#code { ... }` block has the type `void`, so a macro that returns `body.type` takes blocks and expressions alike. A macro's result type may also use the member inside a larger type, such as `*body.type` or `[] body.type`.

## Compiler procedures

`jaic` accepts a declaration of a `#compiler` procedure that it does not provide. Running it at compile time is an error, `unsupported compiler operation`.

`compiler_get_nodes` of a call of an `#expand` macro, and of a block holding one, gives the call its `macro_expansion_block`. [Getting syntax trees](../macros/syntax-trees.md#getting-syntax-trees) says that the result leaves the expanded block out. `jaic` keeps it, because public programs read the block from this result. This may change.

## Compiler messages

No public source states the rules in this section. They are `jaic`'s choice and may change.

### Order of items in a TYPECHECKED message

Each list of a `TYPECHECKED` message has the same order every time the same source is built with the same options. The order is not sorted by name or position, and a metaprogram that needs such an order sorts the items itself.

### Repeating TYPECHECKED_ALL_WE_CAN

`TYPECHECKED_ALL_WE_CAN` arrives at least once in a build that gets that far. It arrives again after code is added, and after further items are type checked. The number of times is not fixed, so a metaprogram that adds code at this phase records that it has done so. Every `TYPECHECKED` message comes before the last `TYPECHECKED_ALL_WE_CAN`.

### Failed builds

A build that fails sends an `ERROR` message and then `COMPLETE`, whose `error_code` says that compilation failed. `COMPLETE` is the last message of its workspace. The phases that arrive are those reached before the error: an error in parsing allows none, and an error in type checking may follow `ALL_SOURCE_CODE_PARSED` and `TYPECHECKED_ALL_WE_CAN`. `ALL_TARGET_CODE_BUILT` does not arrive when the error is in the source. A missing module also sends `FAILED_IMPORT` before the `ERROR`.

## Tests

[`jacket test`](../../tools/jacket-test.md) runs tests; `jaic` builds no test framework into a program.

## Debugging

`jaic -debug_compile_time` serves a debugger for `#run` code and metaprograms. See [Debugging compile-time code](../../tools/debugging-compile-time-code.md).
