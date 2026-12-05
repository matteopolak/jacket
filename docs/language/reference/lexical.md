# Lexical structure

Tokens, literals, comments, identifiers, keywords and statement terminators.

## Tokens

The colon and the equals sign in a declaration are lexed as two distinct tokens. [@absolute-bajoding-2026-11-19-how-declare-variables-jai, 0:00:42]

The lexer produces no `--` token, and only single-dash and triple-dash tokens appear. [@jblow-2018-05-31-livestream-improving-code-positions-reported-r5mrstizva8, 2:03:13]

A tilde designates a relative pointer. [@jblow-2018-06-06-q-after-compiler-demo-small-features, 0:08:33]

Declaring a variable with the triple-dash notation leaves it uninitialized. [@jblow-stream-2019-01-29-game-engine-programming-animation-control, 1:06:19]

```jai
---
```

## Identifiers

The lexer removes backslashes from an identifier, and the resulting name is the same however the identifier was spelled. [@jblow-stream-2023-07-27-weekend-project-lexer, 2:32:51]

The underscore `_` is not supported as an identifier placeholder. [@jblow-stream-2019-09-04-compiler-pro-gramming, 0:15:30]

## Statement terminators

Semicolons are permitted but not required as statement terminators, including after a value that ends with `}`. [@reddit-2022-10-15-it-weird-be-fluent-language-that-ise9mnz] [@reddit-2024-12-19-minor-syntax-question-m2v3di7]

## Integer literals

A binary integer literal begins with `0b`. [@jblow-stream-2022-01-10-delivering-value-people, 2:37:04]

An integer literal's type is determined on its own, and a cast can then be applied to that type. [@jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals, 0:50:22]

### Range

The lexer accepts 9223372036854775807 as an s64 integer literal. [@jblow-stream-2021-03-22-compiler-fixins, 5:00:49] [@jblow-stream-2021-03-22-rescuing-sidney-coleman-from-purgatory-3, 4:35:01]

The minus-signed value -9223372036854775808 is not accepted, and neither are literals whose type would be u64. [@jblow-stream-2021-03-22-compiler-fixins, 5:01:26]

A value outside the range the lexer accepts can be written as a hexadecimal literal. [@jblow-stream-2021-03-22-rescuing-sidney-coleman-from-purgatory-3, 4:35:01]

## Character literals

A character literal behaves as a numeric literal, and the concrete type it takes depends on context. [@jblow-2015-05-08-replacing-printf-part-3, 0:37:42]

## String literals

A string literal is delimited by double quotes. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:30:43]

String literals cannot be altered, including those evaluated at compile time and the characters of a C string literal. [@jblow-stream-2022-09-11-compiler-ez-claps, 2:28:56] [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 0:49:44] [@tsoding-daily-2021-05-18-my-own-programming-language-2-hours, 0:23:38]

The compiler guarantees that each string literal is zero-terminated. [@jblow-stream-2021-05-25-editing-text-files-2, 1:10:52]

Two adjacent string literals are not joined at compile time. [@jblow-2018-06-06-q-after-compiler-demo-small-features, 0:35:40]

Storage of string literals is left to the compiler's implementation. [@jblow-stream-2020-01-08-thanksevening-game-programming-movement-stuff, 1:11:53]

## Pointer literals

A pointer literal with no global variable mapping is usable only in compile-time evaluation, and attempting runtime use of it is likely to crash. [@jblow-stream-2026-01-30-compilerino, 0:48:03]
