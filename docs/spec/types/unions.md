# Unions and tagged unions

Union and tagged-union declarations and use.

## Declaration

A union is declared with the keyword `union` where a struct declaration would use `struct`, at top level or inside a procedure. Unions can be anonymous, and can contain anonymous structs, also nested.[1][2][3][4][5]

## Memory layout

The members of a union share memory, so only one of them holds a value at a time, while a struct holds all of its members at once. An empty union, like an empty struct, has size 0.[6][7][8]

A literal of a union type sets one member. Setting two members that overlap is an error.

Copying a struct that contains a union copies the whole union.[9]

## Tagged unions

A union can declare a tag member, whose enum value says which member is current. Each member is introduced by its tag value, as below. Reading the tag is up to the program: match on it with `if ... == { case ...; }` to tell the variants apart.[10][11]

```jai
Kind :: enum { INT; FLOAT; }

Number :: union kind: Kind {
    .INT   ,, i: s64;
    .FLOAT ,, f: float;
}
```

### Tags and literals

A tag in a tagged union literal is resolved at compile time, which determines the member being set. Naming a tag that has no member in the declaration is an error.[12][13]

## Compile-time values

When compile-time code returns a union that may hold a pointer, the compiler cannot tell whether to treat its contents as a pointer, which must be converted for run time, or as a plain number.[14][15]

[1]: @absolute-bajoding-2026-11-17-you-finally-understand-what-pointer 0:01:41
[2]: @episode-7-unions-2026-11-24-learning-jai-programming 0:27:34
[3]: @jblow-stream-2019-01-29-compiler-progress-report-demo 0:52:40
[4]: @jblow-stream-2023-08-21-compiler-x9vuzatca5c 0:22:44
[5]: @unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics 0:51:06
[6]: @episode-7-unions-2026-11-24-learning-jai-programming 0:26:23
[7]: @episode-7-unions-2026-11-24-learning-jai-programming 0:27:40
[8]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 0:08:10
[9]: @jblow-stream-2020-12-04-debug-then-maybe-lets-documenting-then 2:06:40
[10]: @jblow-stream-2026-03-21-compiler-bit-then-game-debugging 0:41:37
[11]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 2:35:58
[12]: @jblow-stream-2026-06-18-compilerrrrr-q8zrljzo1s0 0:39:00
[13]: @jblow-stream-2026-06-18-compilerrrrr-q8zrljzo1s0 0:34:01
[14]: @raphael-luba-2026-05-14-jai-bindings-generator-episode-69-105 0:36:04
[15]: @raphael-luba-2026-05-14-jai-bindings-generator-episode-69-105 0:37:11
