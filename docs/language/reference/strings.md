# Strings

The `string` type: data, comparison and conversion.

## Representation

The type is named `string`, written in lowercase. [@andreherman-2026-11-26-pong-from-scratch-jai-2-final, 1:21:23]

A string is a struct made of a count and a data pointer. [@valigo-2026-05-19-world-not-ready-jai, 0:16:54]

String data carries no terminator. [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 1:56:06]

### Relative strings

The `string~s8` type corresponds to a struct with two members: a data member of type `pointer~s8 u8` and a count member of type `s8`. [@jblow-stream-2022-01-10-delivering-value-people, 1:37:01]

## Length and bounds checks

The length and the data pointer of a string are tied together for the compiler's analysis, and reading either one neither allocates nor copies the string data. [@jblow-2015-08-05-demo-bounds-check-here-strings-overloading, 1:15:39]

Because a string holds its length, bounds checks apply to string operations by default in debug builds. [@jblow-stream-2021-07-21-discussion-about-notes, 0:24:11]

## Constant strings

A string can be declared as a constant in a data scope. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:28:16]

```jai
a_string :: "Hello, Sailor!";
```

The data member of a constant string does not have constant status at present. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:39:24]

## Substrings

When a substring is built, its count gives its length, and it does not need to be zero-terminated. [@jblow-stream-2022-02-18-i-took-today-off-do-something, 1:15:39]

```jai
sub.data = trimmed.data + start;
sub.count = len;
```

## Compile-time strings

A string computed at compile time may be turned into code and placed into the macro facilities or elsewhere. [@hn-2023-09-03-focus-simple-fast-text-editor-written-37368898]

Before insertion, code built from a string literal is parsed and type-checked by the compiler. [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:22:10]

## Build string

For the build-string operation, the target argument determines where the string is inserted. [@valigo-2025-10-19-test-runner-from-scratch-advanced, 0:16:57]

- A message passed as the target inserts into that message file's scope. [@valigo-2025-10-19-test-runner-from-scratch-advanced, 0:16:57]
- A message import passed as the target inserts into that import's module scope. [@valigo-2025-10-19-test-runner-from-scratch-advanced, 0:17:03]
- A null target inserts into the module scope of the main program. [@valigo-2025-10-19-test-runner-from-scratch-advanced, 0:17:08]
- A target of any other value is an error. [@valigo-2025-10-19-test-runner-from-scratch-advanced, 0:17:14]

## Format strings

A `%` in a Jai format string marks a placeholder, and the C convention of `%s` for strings does not apply. [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 0:29:12]

Within a `print` format string, each `%` uses up the following argument, and `%0` acts exactly like a lone `%`. [@jblow-stream-2025-03-17-documentholio, 1:26:54]

The call below uses `%0` and a bare `%` in one format string. [@jblow-stream-2025-03-17-documentholio, 1:26:54]

```jai
print("My favorite fruit is %0%.", "Juice", "Berry");
```

The compiler verifies `print` format strings during compilation, and a call whose argument count does not match is rejected. [@tsoding-daily-2026-02-28-library-so-bad-they-created-language, 1:05:17]

Jai has no string interpolation feature, though a user-level macro can provide it. [@jblow-stream-2025-03-17-documentholio, 1:31:20]

## String replacement

Matches are located moving left to right, and overlapping matches are not taken into account. [@jblow-stream-2021-10-18-value, 0:45:44]

Applying the replacement operation to a string in read-only memory is invalid, because the operation changes its argument `S` in place. [@jblow-stream-2021-10-18-value, 0:44:12]

## Strings as table keys

Adding an entry to a table keyed by strings does not copy the key automatically. [@jblow-stream-2022-03-13-ui-situation-aw6p0qyyze0, 2:49:50]
