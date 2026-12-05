# Lexical structure

Tokens, literals, comments, identifiers, keywords and statement terminators.

## Identifiers and keywords

An identifier may contain backslashes in its source text, and the lexer removes them. The name it produces is the same however the backslashes were written. [@jblow-stream-2023-07-27-weekend-project-lexer, 2:32:51]

The lexer parses the identifier first, then checks it against the keywords. When a keyword matches, the lexer changes the token's type to that keyword's type. [@jblow-stream-2023-07-27-weekend-project-lexer, 1:47:12]

## Declarations

In a declaration, the colon and the equals sign are separate tokens. The lexer produces no `--` token; the dash tokens it produces are single-dash or triple-dash. [@absolute-bajoding-2026-11-19-how-declare-variables-jai, 0:00:42] [@jblow-2018-05-31-livestream-improving-code-positions-reported, 2:03:13]

The triple-dash notation, used in a declaration, leaves the declared variable uninitialized. The example shows the triple-dash notation written on a line by itself. [@jblow-stream-2019-01-29-game-engine-programming-animation-control, 1:06:19]

```jai
---
```

## Statement terminators

Semicolons are permitted as statement terminators, but they are not required. A statement terminator may be omitted following an expression that ends with `}`. [@reddit-2022-10-15-it-weird-be-fluent-language-that-ise9mnz] [@reddit-2024-12-19-minor-syntax-question-m2v3di7]

## Literals

### Numeric literals

A binary literal begins with the prefix `0b`. An integer literal settles its type on its own, and it may afterwards be cast to another type. [@jblow-stream-2022-01-10-delivering-value-people, 2:37:04] [@jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals, 0:50:22]

The lexer accepts 9223372036854775807 as an `s64` literal, but it does not accept `-9223372036854775808` or integer literals whose values would be `u64`. Integer literals outside the range that the lexer accepts may be written in hexadecimal notation. [@jblow-stream-2021-03-22-compiler-fixins, 5:00:49] [@jblow-stream-2021-03-22-compiler-fixins, 5:01:26] [@jblow-stream-rescuing-sidney-coleman-from-purgatory-3, 4:35:01]

Numeric literals are held as big literals until type checking converts them to the variable's type. A character literal behaves as a numeric literal, and the concrete type it receives depends on the surrounding context. [@jblow-2014-11-09-default-values-explicit-uninitialization-part-1, 0:18:10] [@jblow-2015-05-08-replacing-printf-part-3, 0:37:42]

### String literals

Double quotes enclose every string literal. The text of a string literal is followed by a zero terminator, which the compiler guarantees. Adjacent string literals are not merged at compile time. String literals cannot be modified. The same restriction holds for a string literal evaluated at compile time. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:30:43] [@jblow-stream-2021-05-25-editing-text-files-2, 1:10:52] [@jblow-2018-06-06-q-after-compiler-demo-small-features, 0:35:40] [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 0:49:44] [@jblow-stream-2022-09-11-compiler-ez-claps, 2:28:56]

### Pointer literals

Compile-time execution can produce a pointer literal that is not guaranteed to map to a global variable. Such a pointer can be used during compilation, but using it at run time is likely to crash. [@jblow-stream-2026-01-30-compilerino, 0:46:19] [@jblow-stream-2026-01-30-compilerino, 0:48:03]
