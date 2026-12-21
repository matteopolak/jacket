# Bitwise operators and shifts

Bitwise operators, shifts and swizzling.

## Bitwise operators

The operators `&`, `|` and `^` are bitwise AND, OR and XOR, and they also apply to booleans. Applying `&` to 0b11001100 and 0b10001000 yields 136, which equals 0b10001000. A result bit is one only when both operands have a one in that position.[1][2][3]

Applying `|` to 0b11001100 and 0b10000011 yields 207, which equals 0b11001111. A bit of the result is set wherever either operand has that bit.[4]

The unary `~` operator inverts every bit of its operand. With e as 0xF0F0F0F0, f as 0x12345678 and g as 0x9ABCDEF0, all of type u32, the expression `(e & f) ^ (~e & g)` produces 0x1A3C5E70.[5]

## Shift operators

In infix position the left shift operator is spelled `<<`, and `>>` is the right shift. The same `<<` token also serves as a pointer-to-reference operator.[6][7][8]

Applying a left shift by one to the integer 1 produces 2, and a right shift by one applied to that 2 produces 1. On a signed value, `>>` copies the sign bit into the top bit and the intermediate bits. Adding the `,logical` modifier to `>>` makes the shift a logical right shift, which also applies to signed types.[9][8][10][11]

The `>>=` form applies right shift to a variable and writes the outcome back into it. The `>>=` form accepts the same modifier, written as follows.[12][8][10][11]

```jai
x >>=,logical 1;
```

## Rotate operators

Jai has bitwise integer rotate operators, written `<<<` and `>>>`. They are also written with the glyphs ‹‹‹ and »»». The integer 1 rotated left by one with `<<<` yields 2.[13][14][15]

The expression `(cast(s32) 1) >>> 1` yields -2147483648, the smallest s32 value. In this case the lowest bit wraps around to the most significant position, which is the sign bit.[16]

## Shift amounts

For a shift with a variable amount, the compiler guarantees that the count does not exceed the word size. A shift whose count is at least the word size gives a defined result and not undefined behaviour. Jai's shift operators define their own results rather than following C. An autocast on either operand of a shift or rotate operator is handled correctly.[17][18][19][20]

The `,small` modifier turns off the compiler's check that a variable shift count does not exceed the word size. Constant shift counts do not need it. The left shift operator accepts this modifier.[17][14]

```jai
x := a ‹‹,small b;
```

## Operator precedence

Unary bitwise operators share their precedence with unary minus. The `~` operator is one of them.[21][5]

The `&` operator binds more tightly than `==`, so in `n & 1 == 0` the `&` is evaluated first and its result is compared with 0. With n set to 8, the expression evaluates to true. The `<<` operator binds more tightly than `+`. Setting l to 10 and h to 5, `l << 4 + h` yields 165, the sum of 10 shifted left by 4 and 5.[22][23][24]

## Swizzling

Declaring `place` members in a vector type exposes combinations of its components, such as `XY`, `YZ` and `ZW`, each as a vector of two.[25]

[1]: @jblow-2015-09-23-adding-sound-sample-game 2:23:00
[2]: @jblow-stream-2022-09-11-compiler-ez-claps 0:08:32
[3]: @ivo-balbaert/the_way_to_jai examples/06/6.4_bitwise.jai:13
[4]: @ivo-balbaert/the_way_to_jai examples/06/6.4_bitwise.jai:14
[5]: @gothamor/tokimeki-memorial-english-patch native/src/toolchain/sha256.jai:43
[6]: @jblow-clips-2026-09-15-jonathan-blow-jai-release-plans-compile 0:07:52
[7]: @jblow-2018-02-05-super-stream-sunday-launcher-box-2 0:27:08
[8]: @jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night 0:35:46
[9]: @ivo-balbaert/the_way_to_jai examples/06/6.4_bitwise.jai:6
[10]: @jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night 0:30:44
[11]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 2:09:36
[12]: @asu4net/stb_image_jai modules/stb_image_jai/module.jai:4215
[13]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 1:10:23
[14]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 0:26:11
[15]: @ivo-balbaert/the_way_to_jai examples/06/6.4_bitwise.jai:10
[16]: @goldhorizon/focal src/editors.jai:4572
[17]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 2:09:02
[18]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 2:36:41
[19]: @jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff 2:59:03
[20]: @jblow-stream-2026-01-27-compilersgiving 0:38:11
[21]: @jblow-stream-2021-10-24-late-night-compiler-bugsnax 0:42:49
[22]: @ivo-balbaert/the_way_to_jai examples/06/6.4_bitwise.jai:19
[23]: @gmoshkin/log_viewer main.jai:3930
[24]: @44434241/editool main.jai:823
[25]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 0:59:46
