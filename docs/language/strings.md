# Strings

The `string` type: data, comparison and conversion.

## Representation

A string is a struct of two members, a count and a data pointer, and it is more than a bare data pointer. The compiler gives `string` special handling, so it is not an ordinary struct defined in source code. The type name is the lowercase identifier `string`. The contents of a string can be changed after it is created. [@valigo-2026-05-19-world-not-ready-jai, 0:16:54] [@jblow-2015-09-23-adding-sound-sample-game, 2:14:17] [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js, 2:01:26] [@andreherman-2026-11-26-pong-from-scratch-jai-2-final, 1:21:23] [@jblow-stream-2021-03-22-sidney-coleman-tuesdays, 1:54:59]

## Length and bounds

Each string carries its length in its count. The length and the data pointer are linked, which lets the compiler reason about both, and reading either one neither allocates nor copies the string's data. Debug builds check string operations against bounds as a default setting. [@jblow-2015-08-05-demo-bounds-check-here-strings-overloading, 1:15:39] [@jblow-stream-2021-07-21-discussion-about-notes, 0:24:11]

## Terminator

Strings need no terminating zero byte. A compile-time string constant is given a terminating zero, and compiler-generated strings also carry a trailing zero by default. For C interoperability, the compiler can add a zero byte to compile-time strings, and this has no runtime cost. [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 1:56:06] [@jblow-stream-2019-01-29-animation-enhancements-variables-turning-change, 2:06:55] [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:34:08] [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 0:43:48]

## Substrings

A substring's count is its length, and it does not require a zero terminator. The example below shows how a substring is built from `trimmed`: its data pointer is moved forward by `start`, and its count is set to `len`. [@jblow-stream-2022-02-18-i-took-today-off-do-something, 1:15:39]

```jai
sub.data = trimmed.data + start;
sub.count = len;
```

## Constant strings

A constant string is declared with `::` in a data scope. The data member of a constant string is not declared constant. The example below shows the declaration of a constant string named `a_string`. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:28:16] [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:39:24]

```jai
a_string :: "Hello, Sailor!";
```

## Relative-pointer strings

jaic does not implement relative pointers yet: `~` is rejected by the parser, so the rule below describes Jai but is not checked by the spec tests.

Values of type `string~s8` are equivalent to structs whose data member has type `pointer~s8 u8` and whose count member has type `s8`. The example below shows the declaration of an array of three such values. [@jblow-stream-2022-01-10-delivering-value-people, 1:37:01] [@jblow-stream-2022-01-10-delivering-value-people, 1:36:10]

```jai
strings: [3] string~s8;
```

## Format strings and interpolation

Format strings mark each value position with a bare `%`, and the C `%s` convention is not used. The compiler checks each `print` format string at compile time and warns about a call whose argument count is wrong; a call that still runs with too few arguments prints an error message for the missing value at run time. The language has no built-in string interpolation, but a user can implement interpolation as a macro. [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 0:29:12] [@tsoding-daily-2026-02-28-library-so-bad-they-created-language, 1:05:17] [@jblow-stream-2025-03-17-documentholio, 1:31:20]

Each `%` in a print format string takes the next argument, and `%0` acts exactly as a bare `%` does. The example below shows that `%0` and `%` each consume one argument. [@jblow-stream-2025-03-17-documentholio, 1:26:54]

```jai
print("My favorite fruit is %0%.", "Juice", "Berry");
```

A literal percent sign is written `\%` in the string. The escape stores byte 31, which the format procedures print as `%` without taking an argument. `%%` is two value positions, not an escape.

```jai
print("% is 50\% done\n", "upload");   // upload is 50% done
```

## Conversion to code

Compile-time string values can be turned into code, which is then placed in the macro system or other locations. Code composed from a string literal is parsed and type-checked before it is inserted. [@hn-2023-09-03-focus-simple-fast-text-editor-written-37368898] [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:22:10]

## Build string

When called from metaprogram code, the build-string operation inserts its code into the top-level scope of the main program. The target argument determines the insertion scope, and passing null as the target puts the code in the module scope of the main program. When the target is a message, the code goes into that message file's scope. When the target is a message import, the code goes into that import's module scope. Passing any other kind of target is an error. [@valigo-2025-10-19-test-runner-from-scratch-advanced, 0:16:31] [@valigo-2025-10-19-test-runner-from-scratch-advanced, 0:17:08] [@valigo-2025-10-19-test-runner-from-scratch-advanced, 0:16:57] [@valigo-2025-10-19-test-runner-from-scratch-advanced, 0:17:03] [@valigo-2025-10-19-test-runner-from-scratch-advanced, 0:17:14]
