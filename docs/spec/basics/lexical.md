# Lexical structure

Tokens, literals, comments, identifiers, keywords and statement terminators.

## Tokens

A declaration splits its colon and its equals sign into distinct tokens. A pair of dashes is never lexed as one token: the lexer emits either a single dash or three dashes.[1][2]

A variable declared with the triple-dash form is left uninitialized. The example below shows the triple-dash form by itself.[3]

```jai
---
```

## Statement terminators

A statement ends with a semicolon, so a declaration or expression statement that has none is an error. A statement that ends in a block, such as an `if`, a loop or a procedure body, needs no semicolon after the closing brace, and a stray extra semicolon is accepted.[4]

## Integer literals

A binary integer literal begins with the prefix `0b`. Hexadecimal notation can express values outside the range the lexer accepts.[5][6]

An integer literal may be as large as 18446744073709551615, the largest `u64`; a larger one is an error. A literal that does not fit the type it is given is an error too, so `x: u8 = 256;` is rejected.[7][8][9]

An integer literal determines its type independently. A cast can then change that type.[10]

## Character literals

A character literal is written as `#char` followed by a quoted character. It behaves as a numeric literal, and the context in which it appears fixes its concrete type; where nothing fixes it, as in `x := #char "1";`, it is a `u8`. The example below applies `cast,no_check` to a `#char` literal, converting it to `Key_Code` before it is passed to `is_key_down`.[11][12]

```jai
is_key_down(cast,no_check(Key_Code) #char "D")
```

## String literals

Double quotes delimit a string literal. Two string literals written next to each other are not joined at compile time.[13][14]

The compiler guarantees that every string literal is zero-terminated. A string literal cannot be modified, and this holds for a string literal evaluated at compile time. The characters of a C string literal cannot be changed either.[15][16][17][18][19]

## Pointer literals

A pointer literal obtained from compile-time execution may not be associated with a global variable. Such a literal can be used during compilation but not at runtime, and using it at runtime is likely to crash.[20][21]

[1]: @absolute-bajoding-2026-11-19-how-declare-variables-jai 0:00:42
[2]: @jblow-2018-05-31-livestream-improving-code-positions-reported 2:03:13
[3]: @jblow-stream-2019-01-29-game-engine-programming-animation-control 1:06:19
[4]: @reddit-2022-10-15-it-weird-be-fluent-language-that-ise9mnz
[5]: @jblow-stream-2022-01-10-delivering-value-people 2:37:04
[6]: @jblow-stream-rescuing-sidney-coleman-from-purgatory-3 4:35:01
[7]: @jblow-stream-2021-03-22-compiler-fixins 5:00:49
[8]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays 0:10:51
[9]: @jblow-stream-2021-03-22-compiler-fixins 5:01:26
[10]: @jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals 0:50:22
[11]: @jblow-2015-05-08-replacing-printf-part-3 0:37:42
[12]: @jblow-stream-2022-07-31-value-go-brrrrrrr 1:43:17
[13]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:30:43
[14]: @jblow-2018-06-06-q-after-compiler-demo-small-features 0:35:40
[15]: @jblow-stream-2021-05-25-editing-text-files-2 1:10:52
[16]: @jblow-stream-2020-01-08-thanksevening-game-programming-movement-stuff 1:11:53
[17]: @jblow-stream-2022-09-11-compiler-ez-claps 2:28:56
[18]: @jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice 0:49:44
[19]: @tsoding-daily-2021-05-18-my-own-programming-language-2-hours 0:23:38
[20]: @jblow-stream-2026-01-30-compilerino 0:46:19
[21]: @jblow-stream-2026-01-30-compilerino 0:48:03
