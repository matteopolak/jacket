# Comparison and assignment

Comparison operators produce booleans, and assignment operators copy a value into a variable.

## Assignment

### Statement form

`:=` declares a variable with a value, and `=` assigns to an existing one. An assignment does not return a value: `=` is accepted only at statement level, so the compiler rejects a chained assignment like this one.[1][2][3] An assignment that a `#code` holds runs where it is inserted as a statement.

```jai
d[dp + 55] = d[dp + 41] = -t04;
```

### Meaning of assignment

An assignment copies memory from the source to the destination, so assigning a pointer to a struct to a destination of that struct type copies the struct it points to.[4] An overload of a compound assignment such as `operator +=` receives a pointer to the value it sets.[5][6]

### Comma-separated assignment

Existing variables can be listed in a comma-separated assignment with no colon and no type. The form is only syntax and creates no tuple or other run-time value. One declaration may bind two variables to the two results of a single call.[7][8][9]

When the right-hand side is a single value, every listed variable receives it, and a compound operator applies to each listed variable. Every right-hand value is read before any variable is written, so `x, y = y, x` swaps two variables.[10][11][12][13]

### Compound assignment operators

Each compound assignment operator is the compound form of a binary operator, and it stores the result back into the left operand.[14][15][16]

- `+=` adds its right operand to the left operand and stores the sum there.[17]
- `-=` subtracts the right operand from the variable, so `x -= 1` turns 5 into 4.[14]
- `*=` multiplies the variable by the right operand and stores the product; on a vector, it multiplies every component.[18]
- `/=` divides the variable by the right operand and stores the quotient, so `pixelation /= 2` turns 8 into 4.[19]
- `%=` stores the remainder of `w` divided by `size`, so `w %= size` leaves 2 when `w` is 7 and `size` is 5.[15]
- `&=` keeps only the bits set in both values, so `cpu.psr &= 0x00ffffff` turns 0x12345678 into 0x345678.[20]
- `|=` turns on every bit present in either value, so `win.flags |= flags` combines 0b0101 and 0b0010 into 0b0111, which is 7.[16]
- `^=` stores the bitwise exclusive-or of the variable and the right operand, so `a ^= b` turns 6 into 5 when `b` is 3.[21]
- `<<=` shifts the variable left by the amount on its right, so `cpu.ee_read <<= 1` turns 3 into 6.[22]
- `||=` stores true in the variable when either operand holds true, and stores false only when neither does.[23]

## Comparison

### Results and equality

Comparison operators produce a boolean result. The `==` operator yields true if its two operands are equal, and `!=` yields true if they differ.[24][25]

A comparison between values of unlike types is reported as a type mismatch error. Number types form the exception, so an integer may be compared with a float, and the integer 1 and the float 1.0 compare equal.[26][27]

```jai
print("Are 1 and 1.0 equal? %\n", 1 == 1.0); // => Are 1 and 1.0 equal? true
```

### Ordering

The `<` operator gives true when its left operand is below its right operand, and `>` gives true when the left operand is above the right, so equal operands satisfy neither. The `<=` operator gives true when the left operand is below the right one or equal to it, and `>=` holds when the left operand is not less than the right one.[28][29][30]

Comparisons are evaluated before the `&&` that joins them. With `M` equal to 5, the condition `i >= 0 && i < M && j >= 0 && j < M` holds for `i = 0` with `j = 2`, and fails for `i = -1` with `j = 2` or for `i = 5` with `j = 0`.[30]

### Strings and arrays

The `==` and `!=` operators apply to strings, and two strings are equal when they have the same length and the same bytes. The compiler rejects an `==` comparison between arrays.[31][32][33]

### Structs

`==` is not generated for structs, so comparing two structs needs an `operator ==`, and arrays cannot be compared with `==` either.[34][35]

### Types

Two `Type` values, such as two struct types, are equal exactly when they are the same type.[36]

## Errors

Assigning to a constant, or to anything else that is not a variable, is an error.[37][38]

[1]: @jblow-2023-05-15-treemap-viewer-part-3 1:50:47
[2]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 3:20:52
[3]: @jblow-stream-2021-03-22-making-gains 4:17:14
[4]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 0:00:23
[5]: @jblow-2016-08-23-demo-operator-overloading 0:52:08
[6]: @jblow-2016-08-23-demo-operator-overloading 0:14:27
[7]: @jblow-2015-03-10-arguments-return-values 0:43:29
[8]: @jblow-2015-03-10-arguments-return-values 0:33:05
[9]: @jblow-stream-2023-07-12-treemap-viewer-part-3 0:50:04
[10]: @jblow-2015-03-10-arguments-return-values 0:42:44
[11]: @jblow-stream-2019-01-29-compiler-debugging-simplification-2 0:29:20
[12]: @jblow-2015-03-10-arguments-return-values 0:44:07
[13]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 0:48:03
[14]: @44434241/editool motions.jai:89
[15]: @wz-wahffle/gba source/ring_buffer.jai:6
[16]: @44434241/editool window.jai:680
[17]: @jblow-stream-2021-10-02-line-must-be-drawn-here-jean 4:54:00
[18]: @ivo-balbaert/the_way_to_jai examples/17/17.19_parameter_reference.jai:7
[19]: @byteron/zeon src/main.jai:161
[20]: @wz-wahffle/gba source/arm.jai:308
[21]: @franciscozacarias/imgui-jai-presentation Source/Engine/Imgui/Core.jai:948
[22]: @wz-wahffle/gba source/cart.jai:30
[23]: @44434241/editool main.jai:684
[24]: @tsoding-daily-2021-06-10-proof-that-my-language-turing-complete 1:33:10
[25]: @ivo-balbaert/the_way_to_jai examples/06/6.1_bools.jai:13
[26]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:04:08
[27]: @ivo-balbaert/the_way_to_jai examples/06/6.1_bools.jai:8
[28]: @ivo-balbaert/the_way_to_jai examples/50/50.1_guessing_game_linux.jai:61
[29]: @44434241/editool utils.jai:75
[30]: @ivo-balbaert/the_way_to_jai examples/51/51.2_game_of_life_gui.jai:237
[31]: @jblow-stream-2021-03-25-re-gains-day 1:10:18
[32]: @jblow-stream-2021-03-25-re-gains-day 2:57:04
[33]: @reddit-2025-05-19-why-dont-jai-users-share-their-mt38wxd
[34]: @jblow-2023-05-15-treemap-viewer-part-5 0:01:25
[35]: @jblow-stream-2021-11-13-late-night-compiler-fixprovements 2:07:57
[36]: @jblow-stream-2020-06-22-game-programming-animation-related-stuff-7 1:47:08
[37]: @valigo-2026-05-19-world-not-ready-jai 0:02:49
[38]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays 0:12:48
