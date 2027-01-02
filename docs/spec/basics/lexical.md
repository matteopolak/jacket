# Lexical structure

The lexical structure covers tokens, statement terminators, identifiers and literals.

Reserved words are listed in the [keyword index](../index-keywords.md).

## Tokens

In a declaration, the colon and the equals sign are separate tokens. Two dashes are not one token: the lexer reads either a single dash or three.[1][2]

Three dashes, `---`, leave a variable uninitialized.[3]

```jai
buffer: [256] u8 = ---;
```

## Statement terminators

A statement ends with a semicolon, so a declaration or expression statement that has none is an error. A statement that ends in a block, such as an `if`, a loop or a procedure body, needs no semicolon after the closing brace, and a stray extra semicolon is accepted.[4]

## Identifiers

An identifier can be written with backslashes inside it, which aligns names in columns. The lexer removes them, so the identifier is the same however it was written.[5][6]

## Integer literals

A binary integer literal begins with `0b`, and a hexadecimal one with `0x`.[7]

An integer literal may be as large as 18446744073709551615, which is the largest `u64`. A larger literal is an error. A literal that does not fit the type it is given is an error too, so `x: u8 = 256;` is rejected.[8][9][10]

An integer literal has a type of its own, which a cast can change.[11]

## Character literals

A character literal is written as `#char` followed by a quoted character. It behaves as a numeric literal, and the context in which it appears fixes its concrete type; where nothing fixes it, as in `x := #char "1";`, it is a `u8`. A `cast` can convert it like any other number, here to `Key_Code` before it is passed to `is_key_down`.[12][13]

```jai
is_key_down(cast,no_check(Key_Code) #char "D")
```

## String literals

Double quotes delimit a string literal, and two string literals written next to each other are not joined.[14][15]

Every string literal is followed by a zero byte. The characters of a string literal cannot be modified, including one used at compile time.[16][17][18][19][20]

## Pointers made at compile time

A pointer produced by compile-time execution may not be stored in a global variable. Such a pointer can be used during compilation but not at run time, where using it is likely to crash.[21][22]

[1]: @absolute-bajoding-2026-11-19-how-declare-variables-jai 0:00:42
[2]: @jblow-2018-05-31-livestream-improving-code-positions-reported 2:03:13
[3]: @jblow-stream-2019-01-29-game-engine-programming-animation-control 1:06:19
[4]: @reddit-2022-10-15-it-weird-be-fluent-language-that-ise9mnz
[5]: @jblow-stream-2023-07-27-weekend-project-lexer 2:32:51
[6]: @valentin-ignatev-2026-04-16-ai-jai-future-programming 0:17:03
[7]: @jblow-stream-2022-01-10-delivering-value-people 2:37:04
[8]: @jblow-stream-2021-03-22-compiler-fixins 5:00:49
[9]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays 0:10:51
[10]: @jblow-stream-2021-03-22-compiler-fixins 5:01:26
[11]: @jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals 0:50:22
[12]: @jblow-2015-05-08-replacing-printf-part-3 0:37:42
[13]: @jblow-stream-2022-07-31-value-go-brrrrrrr 1:43:17
[14]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:30:43
[15]: @jblow-2018-06-06-q-after-compiler-demo-small-features 0:35:40
[16]: @jblow-stream-2021-05-25-editing-text-files-2 1:10:52
[17]: @jblow-stream-2020-01-08-thanksevening-game-programming-movement-stuff 1:11:53
[18]: @jblow-stream-2022-09-11-compiler-ez-claps 2:28:56
[19]: @jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice 0:49:44
[20]: @tsoding-daily-2021-05-18-my-own-programming-language-2-hours 0:23:38
[21]: @jblow-stream-2026-01-30-compilerino 0:46:19
[22]: @jblow-stream-2026-01-30-compilerino 0:48:03
