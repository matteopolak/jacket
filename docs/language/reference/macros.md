# Macros and code values

Macros, `#expand`, `#code` values, backticks and code insertion.

## Macro declarations

A macro is declared like a function and marked with `#expand` for compile-time expansion. [@community-videos-3, 0:10:08] [@community-videos-3, 0:25:02]

A macro expands where it is called by inserting copies of syntax-tree nodes from its body. [@community-videos-10, 0:44:30] [@stream-archives-72, 1:29:10]

Macros have their own local scopes. [@stream-archives-57, 2:35:54]

Identifiers inside a hygienic macro follow the macro’s normal scope chain, regardless of where the macro is called. [@stream-archives-72, 0:08:43]

A hygienic macro must explicitly export identifiers that should be visible in an enclosing scope. [@community-videos-3, 2:30:31]

A backtick in a macro inserts the following item into the surrounding scope. [@community-videos-16, 1:25:47]

## Code values

The `#code` directive marks its contents as code and introduces a value of type `code`. [@community-videos-3, 2:28:10] [@community-videos-4, 0:08:24]

Code values can be passed as data to functions. [@community-videos-4, 0:10:36]

A `#code` value has no runtime meaning. [@reddit-107, 289]

The compiler checks that code inside `#code` parses, even when it does not execute that code. [@community-videos-3, 2:33:04]

Code inserted as a string is parsed, lexed, and type-checked during compilation. [@community-videos-3, 2:24:57]

Inserted code remains subject to static type checking. [@community-videos-4, 0:10:55]

Jai does not support unquoting nested code chunks or concatenating code chunks together. [@community-videos-3, 2:35:30]
