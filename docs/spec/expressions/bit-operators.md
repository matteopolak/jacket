# Bitwise operators and shifts

Bitwise operators work on the bits of integers, and shifts and rotations move them.

## Bitwise operators

The operators `&`, `|` and `^` are bitwise AND, OR and XOR, and they also apply to booleans. A result bit of `&` is one only when both operands have a one in that position, so applying it to 0b11001100 and 0b10001000 yields 136, which equals 0b10001000.[1][2][3]

A bit of the result of `|` is set wherever either operand has that bit: 0b11001100 and 0b10000011 give 207, which equals 0b11001111.[4]

The unary `~` operator inverts every bit of its operand. With `e` as 0xF0F0F0F0, `f` as 0x12345678 and `g` as 0x9ABCDEF0, all of type `u32`, the expression `(e & f) ^ (~e & g)` produces 0x1A3C5E70.[5]

[Precedence and associativity](operators.md#precedence-and-associativity) says how these operators group.

## Shift operators

In infix position, `<<` is the left shift and `>>` is the right shift. A prefix `<<p` is the older, deprecated form of `p.*`.[6][7][8]

A left shift of the integer 1 by one produces 2, and a right shift of that 2 by one produces 1. On a signed value, `>>` copies the sign bit into the vacated bits, and the `,logical` modifier makes the shift logical, also on signed types.[9][8][10][11] The `,small` modifier, as in `a <<,small b`, states that the count is less than the width of the value, so that the shift needs no check of it.[12]

The `>>=` form applies a right shift to a variable and writes the outcome back into it. It accepts the `,logical` modifier too.[13][8][10][11]

```jai
x >>=,logical 1;
```

## Rotate operators

Jai has bitwise integer rotate operators, written `<<<` and `>>>`. The integer 1 rotated left by one with `<<<` yields 2.[14][15]

The expression `(cast(s32) 1) >>> 1` yields -2147483648, the smallest `s32` value, because the lowest bit wraps around to the most significant position, which is the sign bit.[16]

## Shift amounts

A shift whose count is at least the width of the type has a defined result, not undefined behaviour: `<<` gives 0, and `>>` gives 0, or -1 for a negative signed value. Jai's shift operators define their own results rather than following C.[17][18]

## Swizzling

Overlaying members in a vector struct with `#overlay` (formerly `#place`) exposes combinations of its components, such as `XY`, `YZ` and `ZW`, each as a vector of two.[19]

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
[12]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 2:09:02
[13]: @asu4net/stb_image_jai modules/stb_image_jai/module.jai:4215
[14]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 1:10:23
[15]: @ivo-balbaert/the_way_to_jai examples/06/6.4_bitwise.jai:10
[16]: @goldhorizon/focal src/editors.jai:4572
[17]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 2:36:41
[18]: @jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff 2:59:03
[19]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 0:59:46
