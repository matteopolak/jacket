# String literal locations

`String_Literal.location_of_byte(literal, byte)` maps a byte of a string literal's value to its source location. A compile-time check of a string, such as an SQL query, a pattern or a format string, can then report the exact character. Usage is in the module's doc comment.

When `ok` is false, the location is where the literal starts, so it is always safe to report at. `ok` is false when the decoded text differs from the node's `_string`, for example when the string was built at compile time or the file changed. Columns are bytes.

## How locations are found

Literal nodes carry the file and the start line and column. The module re-reads the file, finds the literal and decodes it the way the lexer does. It records the source offset of each output byte. In the editor the file comes through the language server's overlay, so unsaved text counts.

- Quoted literals handle every escape and line continuation. A byte from an escape maps to its backslash.
- Here-strings handle the `,cr` and `,\%` flags.

## Changing it

A new escape or here-string flag in the lexer (`crates/jaic-syntax/src/lexer/scan.rs`) needs the same case in `decode_quoted` or `decode_here`. Until then, those literals report `ok == false` rather than a wrong place.
