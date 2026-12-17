# Changing String literal locations

Notes for changing the code behind [String literal locations](../../../extensions/string-literal.md).

A new escape or here-string flag in the lexer (`crates/jaic-syntax/src/lexer/scan.rs`) needs the same case in `decode_quoted` or `decode_here`. Until then, those literals report `ok == false`.
