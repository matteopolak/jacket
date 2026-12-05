# Bitwise operators and shifts

Bitwise operators, shifts and swizzling.

## Bitwise operators

Bitwise AND, OR and XOR accept boolean operands. [@jblow-stream-2022-09-11-compiler-ez-claps, 0:08:32]
The compiler has no logical XOR operator. [@jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe, 3:35:16]
Bitwise unary operators share precedence with unary negation. [@jblow-stream-2021-10-24-late-night-compiler-bugsnax, 0:42:49]

## Shift operators

The shift operators are `<<` and `>>`. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:10:46]
Shift semantics are defined by the language itself, independent of C. [@jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff, 2:59:03]
A shift whose amount is at least the word size yields a correct, defined result rather than undefined behavior. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:26:11] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 2:36:41]

### Right shifts

Shifting a signed value right copies the sign bit into the high-order positions. [@jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night, 0:35:46]
The `,logical` modifier on `>>` makes the right shift logical on signed types, as in the line below. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 2:09:36]

```jai
x >>,logical y
```

The logical form also applies to shift-assignment, as in the line below. [@jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night, 0:30:44]

```jai
x >>=,logical 1;
```

### Shift amounts

For a variable shift amount, the compiler guarantees that the amount does not exceed the word size. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 2:09:02]
The `,small` modifier on a shift operator turns off that check for variable shift amounts, as in the line below. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 2:09:02]

```jai
x ;= a <<,small b;
```

A constant shift amount does not need `,small`. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:26:11]

## Rotate operators

Integer rotation uses `<<<` and `>>>`. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:10:23]

## Vector swizzling

Place members of a vector type can group components; `XY` and `YZ` are then two-component values. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:59:46]
