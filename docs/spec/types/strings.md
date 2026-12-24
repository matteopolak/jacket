# Strings

The `string` type: data, comparison and conversion.

## Representation

A string is a struct of two members, a count and a data pointer, and it is more than a bare data pointer. The compiler gives `string` special handling, so it is not an ordinary struct defined in source code. The type name is the lowercase identifier `string`. The contents of a string can be changed after it is created.[1][2][3][4][5]

## Length and bounds

Each string carries its length in its count. The length and the data pointer are linked, which lets the compiler reason about both, and reading either one neither allocates nor copies the string's data. Debug builds check string operations against bounds as a default setting.[6][7]

## Terminator

Strings need no terminating zero byte. A compile-time string constant is given a terminating zero, and compiler-generated strings also carry a trailing zero by default. For C interoperability, the compiler can add a zero byte to compile-time strings, and this has no runtime cost.[8][9][10][11]

## Substrings

A substring's count is its length, and it does not require a zero terminator. The example below shows how a substring is built from `trimmed`: its data pointer is moved forward by `start`, and its count is set to `len`.[12]

```jai
sub.data = trimmed.data + start;
sub.count = len;
```

## Constant strings

A constant string is declared with `::` in a data scope. The data member of a constant string is not declared constant. The example below shows the declaration of a constant string named `a_string`.[13][14]

```jai
a_string :: "Hello, Sailor!";
```

A double-quoted string may span lines. Each line ending in it is `\n`, also in a file with CRLF line endings.

## Relative-pointer strings

jaic does not implement relative pointers yet: `~` is rejected by the parser, so the rule below describes Jai but is not checked by the spec tests.

Values of type `string~s8` are equivalent to structs whose data member has type `pointer~s8 u8` and whose count member has type `s8`. The example below shows the declaration of an array of three such values.[15][16]

```jai
strings: [3] string~s8;
```

## Format strings and interpolation

Format strings mark each value position with a bare `%`, and the C `%s` convention is not used. The compiler checks each `print` format string at compile time and warns about a call whose argument count is wrong; a call that still runs with too few arguments prints an error message for the missing value at run time. The language has no built-in string interpolation, but a user can implement interpolation as a macro.[17][18][19]

Each `%` in a print format string takes the next argument, and `%0` acts exactly as a bare `%` does. The example below shows that `%0` and `%` each consume one argument.[20]

```jai
print("My favorite fruit is %0%.", "Juice", "Berry");
```

A literal percent sign is written `\%` in the string. The escape stores byte 31, which the format procedures print as `%` without taking an argument. `%%` is two value positions, not an escape.

```jai
print("% is 50\% done\n", "upload");   // upload is 50% done
```

## Conversion to code

Compile-time string values can be turned into code, which is then placed in the macro system or other locations. Code composed from a string literal is parsed and type-checked before it is inserted.[21][22]

## Build string

When called from metaprogram code, the build-string operation inserts its code into the top-level scope of the main program. The target argument determines the insertion scope, and passing null as the target puts the code in the module scope of the main program. When the target is a message, the code goes into that message file's scope. When the target is a message import, the code goes into that import's module scope. Passing any other kind of target is an error.[23][24][25][26][27]

[1]: @valigo-2026-05-19-world-not-ready-jai 0:16:54
[2]: @jblow-2015-09-23-adding-sound-sample-game 2:14:17
[3]: @jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js 2:01:26
[4]: @andreherman-2026-11-26-pong-from-scratch-jai-2-final 1:21:23
[5]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays 1:54:59
[6]: @jblow-2015-08-05-demo-bounds-check-here-strings-overloading 1:15:39
[7]: @jblow-stream-2021-07-21-discussion-about-notes 0:24:11
[8]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 1:56:06
[9]: @jblow-stream-2019-01-29-animation-enhancements-variables-turning-change 2:06:55
[10]: @jblow-2018-02-13-demo-arguments-after-varargs-array-bool 0:34:08
[11]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 0:43:48
[12]: @jblow-stream-2022-02-18-i-took-today-off-do-something 1:15:39
[13]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:28:16
[14]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:39:24
[15]: @jblow-stream-2022-01-10-delivering-value-people 1:37:01
[16]: @jblow-stream-2022-01-10-delivering-value-people 1:36:10
[17]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 0:29:12
[18]: @tsoding-daily-2026-02-28-library-so-bad-they-created-language 1:05:17
[19]: @jblow-stream-2025-03-17-documentholio 1:31:20
[20]: @jblow-stream-2025-03-17-documentholio 1:26:54
[21]: @hn-2023-09-03-focus-simple-fast-text-editor-written-37368898
[22]: @wookash-podcast-2026-04-22-valigos-cursed-jai-macros 0:22:10
[23]: @valigo-2025-10-19-test-runner-from-scratch-advanced 0:16:31
[24]: @valigo-2025-10-19-test-runner-from-scratch-advanced 0:17:08
[25]: @valigo-2025-10-19-test-runner-from-scratch-advanced 0:16:57
[26]: @valigo-2025-10-19-test-runner-from-scratch-advanced 0:17:03
[27]: @valigo-2025-10-19-test-runner-from-scratch-advanced 0:17:14
