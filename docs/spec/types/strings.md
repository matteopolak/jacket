# Strings

The `string` type: data, comparison and conversion.

## Representation

A string is a struct of two members, a count and a data pointer. The type name is `string`, and the compiler treats it specially. The bytes of a string allocated at run time can be changed; those of a literal cannot.[1][2][3][4][5]

## Length and bounds

Each string carries its length in its `count`, and reading the count or the data pointer neither allocates nor copies. Indexing a string is bounds-checked by default.[6][7]

## Terminator

A string does not need a terminating zero byte, because its count gives its length. Compile-time string constants and compiler-generated strings are nevertheless followed by one, so they can be passed to C, at no run-time cost.[8][9][10][11]

## Substrings

A substring shares the original's bytes, so it needs no zero terminator. The example below builds one from `trimmed` by moving the data pointer forward by `start` and setting the count to `len`.[12]

```jai
sub.data = trimmed.data + start;
sub.count = len;
```

## Constant strings

A constant string is declared with `::`. The example below declares a constant string named `a_string`.[13]

```jai
a_string :: "Hello, Sailor!";
```

A double-quoted string may span lines. Each line ending in it is `\n`, also in a file with CRLF line endings.

## Relative-pointer strings

Relative pointers (`~`) were removed from the language.[14] The rule below describes the removed syntax.

Values of type `string~s8` are equivalent to structs whose data member has type `pointer~s8 u8` and whose count member has type `s8`. The example below shows the declaration of an array of three such values.[15][16]

```jai
strings: [3] string~s8;
```

## Format strings and interpolation

A format string marks each value position with a bare `%`; there are no C-style `%s` specifiers. The compiler warns when a `print` call with a constant format string has the wrong number of arguments, and a missing argument also prints an error message at run time. There is no built-in string interpolation, but a macro can implement it.[17][18][19]

Each `%` takes the next argument. `%1`, `%2` and so on name an argument by position, and `%0` acts like a bare `%`.[20]

```jai
print("My favorite fruit is %0%.", "Juice", "Berry");
```

A literal percent sign is written `\%` in the string. The escape stores byte 31, which the format procedures print as `%` without taking an argument. `%%` is two value positions, not an escape.

```jai
print("% is 50\% done\n", "upload");   // upload is 50% done
```

## Conversion to code

A compile-time string can be turned into code with `#insert`, including inside macros. The inserted string is parsed and type-checked like written code.[21][22]

## Build string

A metaprogram adds a string of code to a program with `add_build_string`, which by default adds it at the top level of the workspace's main program. The target argument chooses the scope: `null` gives the module scope of the main program, a file message the scope of that file, and an import message the module scope of that import. Other targets are errors.[23][24][25][26][27]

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
[14]: @jblow-stream-2025-03-17-documentholio 1:39:44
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
