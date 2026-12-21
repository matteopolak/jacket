# Bitwise operators and shifts

Bitwise operators, shifts and swizzling.

## Bitwise operators

Jai supports bitwise operators. The bitwise AND, OR and XOR operators also accept boolean operands. The compiler has no logical XOR operator.[1][2][3]

Unary bitwise operators rank equal to unary minus in precedence. The compiler accepts bitwise OR on floating-point operands without an error. Such an operation is passed to the LLVM backend, which lacks support for it.[4][5]

## Shift operators

The `<<` and `>>` operators have defined semantics and do not follow C's rules. A shift whose amount is equal to or greater than the word size gives a defined, reasonable result rather than undefined behaviour. For a signed value, a right shift copies the sign bit across the high and intermediate bits.[6][7][8]

## Shift modifiers

A shift operator accepts a `,small` modifier. For a variable shift amount, the compiler ensures that the amount does not exceed the word size, and `,small` disables this check. When the shift amount is a constant, `,small` is unnecessary. The example shows `,small` on a left shift by the variable `b`.[9][10]

```jai
x ;= a <<,small b;
```

The `,logical` modifier applied to `>>` performs a logical right shift, including on signed types. The example shows a logical right shift of `x` by `y`.[11]

```jai
x >>,logical y
```

A logical right shift can also be written in assignment form, using `>>=` followed by the `,logical` modifier. The example shows that form shifting `x` right by the constant 1.[12]

```jai
x >>=,logical 1;
```

## Rotate operators

The rotate operators are `<<<` and `>>>`, and both are bitwise integer rotate operators.[13][7]

## Swizzling

A vector type can have `place` members that expose combinations of its components, such as `XY` and `YZ`. Each such combination is a two-component vector, and `ZW` is one too.[14]

[1]: @jblow-2015-09-23-adding-sound-sample-game 2:23:00
[2]: @jblow-stream-2022-09-11-compiler-ez-claps 0:08:32
[3]: @jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe 3:35:16
[4]: @jblow-stream-2021-10-24-late-night-compiler-bugsnax 0:42:49
[5]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 5:01:44
[6]: @jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff 2:59:03
[7]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 2:36:41
[8]: @jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night 0:35:46
[9]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 2:09:02
[10]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 0:26:11
[11]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 2:09:36
[12]: @jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night 0:30:44
[13]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 1:10:23
[14]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 0:59:46
