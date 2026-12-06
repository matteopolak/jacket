# Lexical structure

Tokens, literals, comments, identifiers, keywords and statement terminators.

## Tokens

A declaration splits its colon and its equals sign into distinct tokens. A pair of dashes is never lexed as one token: the lexer emits either a single dash or three dashes. [@absolute-bajoding-2026-11-19-how-declare-variables-jai, 0:00:42] [@jblow-2018-05-31-livestream-improving-code-positions-reported, 2:03:13]

A variable declared with the triple-dash form is left uninitialized. The example below shows the triple-dash form by itself. [@jblow-stream-2019-01-29-game-engine-programming-animation-control, 1:06:19]

```jai
---
```

## Statement terminators

Semicolons may be used as terminators, but a program does not need them. [@reddit-2022-10-15-it-weird-be-fluent-language-that-ise9mnz]

## Integer literals

A binary integer literal begins with the prefix `0b`. Hexadecimal notation can express values outside the range the lexer accepts. [@jblow-stream-2022-01-10-delivering-value-people, 2:37:04] [@jblow-stream-rescuing-sidney-coleman-from-purgatory-3, 4:35:01]

The lexer accepts 9223372036854775807 as an `s64` literal. It rejects -9223372036854775808, and it also rejects integer literals whose values would have type `u64`. [@jblow-stream-2021-03-22-compiler-fixins, 5:00:49] [@jblow-stream-2021-03-22-sidney-coleman-tuesdays, 0:10:51] [@jblow-stream-2021-03-22-compiler-fixins, 5:01:26]

An integer literal determines its type independently. A cast can then change that type. [@jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals, 0:50:22]

## Character literals

A character literal is written as `#char` followed by a quoted character. It behaves as a numeric literal, and the context in which it appears fixes its concrete type. The example below applies `cast, no_check` to a `#char` literal, converting it to `Key_Code` before it is passed to `is_key_down`. [@jblow-2015-05-08-replacing-printf-part-3, 0:37:42] [@jblow-stream-2022-07-31-value-go-brrrrrrr, 1:43:17]

```jai
is_key_down (cast, no_check (Key_Code) #char "D")
```

## String literals

Double quotes delimit a string literal. Two string literals written next to each other are not joined at compile time. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:30:43] [@jblow-2018-06-06-q-after-compiler-demo-small-features, 0:35:40]

The compiler guarantees that every string literal is zero-terminated. A string literal cannot be modified, and this holds for a string literal evaluated at compile time. The characters of a C string literal cannot be changed either. [@jblow-stream-2021-05-25-editing-text-files-2, 1:10:52] [@jblow-stream-2020-01-08-thanksevening-game-programming-movement-stuff, 1:11:53] [@jblow-stream-2022-09-11-compiler-ez-claps, 2:28:56] [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 0:49:44] [@tsoding-daily-2021-05-18-my-own-programming-language-2-hours, 0:23:38]

## Pointer literals

A pointer literal obtained from compile-time execution may not be associated with a global variable. Such a literal can be used during compilation but not at runtime, and using it at runtime is likely to crash. [@jblow-stream-2026-01-30-compilerino, 0:46:19] [@jblow-stream-2026-01-30-compilerino, 0:48:03]
