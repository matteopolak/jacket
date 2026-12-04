# Directives and notes

The `#` directives (`#run`, `#insert`, `#if`, `#import`, `#load` and others) and `@` notes.

## Compile-time execution

`#run` executes code during compilation. [@community-videos-4, 0:11:34]

A `#run` function can return a type at compile time. [@community-videos-9, 0:34:17]

A `#run` procedure cannot access a variable in an enclosing stack frame because closures are unsupported. [@community-videos-4, 0:25:22]

A `run` expression can return a value that is assigned at compile time. [@community-videos-10, 0:44:41]

A `run` block executes when the compiler compiles the function that contains it. [@community-videos-10, 4:05:19]

A `run` directive executes code at compile time without necessarily inserting code. [@community-videos-10, 0:44:36]

`#run.host` executes code in the host shadow workspace during cross-compilation. [@community-videos-15, 4:15:11]

During cross-compilation, a run in the target workspace without `#run.host` has restricted capabilities and can fail on operations that interact with the environment. [@community-videos-15, 4:16:11]

`run return foo` can run without `#run.host` because it does not interact with the environment. [@community-videos-15, 4:16:14]

A `#run` directive inside a macro definition does not execute while the macro is being defined. [@stream-archives-64, 3:27:55]

A procedure must compile before it runs, so a compile error while compiling the procedure can occur before its intended error message runs. [@jblow-streams-8, 0:51:56]

Run directives can produce a circular dependency error if each waits for the other to insert names. [@jblow-talks-4, 1:28:40]

The compiler uses dependencies to determine when run directives execute. [@stream-archives-90, 1:53:47]

`#attempt_run` adds stalled stallable run directives back into the code. [@stream-archives-26, 4:00:43]

## Conditional compilation

`#if` selects code based on compile-time conditions such as the operating system. [@community-videos-10, 1:16:00]

A `#if` condition can test whether `OS` equals an operating-system enum value. [@community-videos-15, 5:00:01]

A `#if` condition can test whether `OS` equals either of two operating-system enum values using `||`. [@community-videos-15, 5:00:29]

A `static if` branch is not a lexical scope and can insert declarations into its outer scope by default. [@stream-archives-83, 2:20:28]

Code inside a `static if` must parse correctly, but it does not have to type-check correctly. [@stream-archives-62, 1:40:48]

A procedure named in a call inside a `static if` does not have to exist. [@stream-archives-62, 1:41:02]

## Code insertion

`#insert` inserts a code value into the program. [@community-videos-4, 0:08:48]

A string literal passed to `#insert` is parsed as code and must be syntactically valid before insertion. [@community-videos-4, 0:09:48]

Code supplied to `#insert` is type checked when it is inserted. [@community-videos-4, 0:09:03]

`#insert` can insert the result of compile-time execution into the target program. [@community-videos-4, 0:15:24]

The compiler rejects an attempt to insert a non-constant value. [@community-videos-3, 2:36:15]

## Imports and loading

A module imported with `#import` has type `Type`. [@reddit-20]

A module can be assigned to a constant name, which namespaces access to its members. [@community-videos-4, 0:05:14]

A procedure used by a caller can be placed in another file included with `#load`. [@jblow-talks-2, 0:07:42]

A name-mapping expression for `#load` or `#import` must be a procedure with exactly one argument and exactly one return value. [@jblow-streams-3, 0:15:45]

## Notes

Jai notes are text strings introduced with `@`. [@reddit-31]

A struct member annotated with `@NoSerialize` is excluded from serialization and deserialization. [@gist-1]
