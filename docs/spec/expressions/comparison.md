# Comparison and assignment

Comparison, equality and assignment operators.

## Assignment

### Statement form

Jai accepts `:=` as an assignment form. An assignment does not return a value. The `=` operator is accepted only at statement level and cannot appear inside an expression, so the compiler rejects the chained assignment below.[1][2][3] An assignment that a `#code` holds runs where it is inserted as a statement.

```jai
d[dp + 55] = d[dp + 41] = -t04;
```

### Meaning of assignment

An assignment copies memory from the source to the destination. The assigning operator is called with a pointer to the value it sets. A declaration does not perform the same operations as an assignment.[4][5][6]

### Conversions

Assigning a pointer to a destination of its pointee type makes Jai dereference the pointer automatically. The bit-op assignment operators do not dereference pointers implicitly. Arrays built locally can be stored into a destination, and the cast is applied automatically. Such an array can be created with `[..]` on the stack.[7][8][9]

### Comma-separated assignment

Variables that already exist can be listed in a comma-separated assignment with no colon and no type. The form is handled in syntax alone, and it creates no tuple or other runtime value. One declaration may bind two variables to the two results of a single expression.[10][11][12]

Each listed variable receives the value when the right-hand side is one value and not a list. A single right-hand value is accepted when it is a literal or a constant identifier. Comma-separated assignment works with every assignment operator, so a compound operator applies to each listed variable. Every right-hand value is read before any variable is written, so `x, y = y, x` swaps two variables.[13][14][15][16]

### Compound assignment operators

Each compound assignment operator is the compound form of a binary operator. The result is stored back into the left operand.[17][18][19]

- `+=` adds its right operand to the left operand and stores the sum there.[20]
- `-=` subtracts the right operand from the variable, so `x -= 1` turns 5 into 4.[17]
- `*=` multiplies the variable by the right operand and stores the product; on a vector, it multiplies every component.[21]
- `/=` divides the variable by the right operand and stores the quotient, so `pixelation /= 2` turns 8 into 4.[22]
- `%=` stores the remainder of `w` divided by `size`, so `w %= size` leaves 2 when `w` is 7 and `size` is 5.[18]
- `&=` keeps only the bits set in both values, so `cpu.psr &= 0x00ffffff` turns 0x12345678 into 0x345678.[23]
- `|=` turns on every bit present in either value, so `win.flags |= flags` combines 0b0101 and 0b0010 into 0b0111, which is 7.[19]
- `^=` stores the bitwise exclusive-or of the variable and the right operand, so `a ^= b` turns 6 into 5 when `b` is 3.[24]
- `<<=` shifts the variable left by the amount on its right, so `cpu.ee_read <<= 1` turns 3 into 6.[25]
- `||=` stores true in the variable when either operand holds true, and stores false only when neither does.[26]

## Comparison

### Results and equality

Comparison operators produce a boolean result. The `!=` operator yields true if its two operands differ.[27][28]

A comparison between values of unlike types is reported as a type mismatch error. Number types form the exception, so an integer may be compared with a float. The integer 1 and the float 1.0 compare equal, as the following shows.[29][30]

```jai
print("Are 1 and 1.0 equal? %\n", 1 == 1.0); // => Are 1 and 1.0 equal? true
```

### Ordering

The `<` operator gives true when its left operand is below its right operand, and `>` gives true when the left operand is above the right. Equal operands satisfy neither operator. The `<=` operator gives true when the left operand is below the right one or equal to it. The `>=` operator holds when the left operand is not less than the right one.[31][32][33]

Comparisons are evaluated before the `&&` that joins them. With M equal to 5, the condition `i >= 0 && i < M && j >= 0 && j < M` holds for i = 0 with j = 2, and fails for i = -1 with j = 2 or for i = 5 with j = 0.[33]

### Strings and arrays

The `==` and `!=` operators apply to strings. Two strings with the same length are equal, and two strings of different lengths are unequal. At present the compiler rejects an `==` comparison between arrays.[34][35][36]

### Struct types

Two struct types compare equal exactly when they are the same struct. A comparison of two different struct types produces a compile-time error.[37][38]

## Errors

Reassigning a constant is reported as an error by the compiler. An invalid lvalue on the left of an assignment is an error, regardless of how large that lvalue is.[39][40]

[1]: @jblow-2023-05-15-treemap-viewer-part-3 1:50:47
[2]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 3:20:52
[3]: @jblow-stream-2021-03-22-making-gains 4:17:14
[4]: @jblow-2016-08-23-demo-operator-overloading 0:52:08
[5]: @jblow-2016-08-23-demo-operator-overloading 0:14:27
[6]: @jblow-2017-12-20-compiler-debugging-simplification-nov-27-c 1:57:19
[7]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 0:00:23
[8]: @reddit-2025-05-19-why-dont-jai-users-share-their-mt38sf7
[9]: @jblow-stream-2021-04-17-do-things-document-ship 1:41:20
[10]: @jblow-2015-03-10-arguments-return-values 0:43:29
[11]: @jblow-2015-03-10-arguments-return-values 0:33:05
[12]: @jblow-stream-2023-07-12-treemap-viewer-part-3 0:50:04
[13]: @jblow-2015-03-10-arguments-return-values 0:42:44
[14]: @jblow-stream-2019-01-29-compiler-debugging-simplification-2 0:29:20
[15]: @jblow-2015-03-10-arguments-return-values 0:44:07
[16]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 0:48:03
[17]: @44434241/editool motions.jai:89
[18]: @wz-wahffle/gba source/ring_buffer.jai:6
[19]: @44434241/editool window.jai:680
[20]: @jblow-stream-2021-10-02-line-must-be-drawn-here-jean 4:54:00
[21]: @ivo-balbaert/the_way_to_jai examples/17/17.19_parameter_reference.jai:7
[22]: @byteron/zeon src/main.jai:161
[23]: @wz-wahffle/gba source/arm.jai:308
[24]: @franciscozacarias/imgui-jai-presentation Source/Engine/Imgui/Core.jai:948
[25]: @wz-wahffle/gba source/cart.jai:30
[26]: @44434241/editool main.jai:684
[27]: @tsoding-daily-2021-06-10-proof-that-my-language-turing-complete 1:33:10
[28]: @ivo-balbaert/the_way_to_jai examples/06/6.1_bools.jai:13
[29]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:04:08
[30]: @ivo-balbaert/the_way_to_jai examples/06/6.1_bools.jai:8
[31]: @ivo-balbaert/the_way_to_jai examples/50/50.1_guessing_game_linux.jai:61
[32]: @44434241/editool utils.jai:75
[33]: @ivo-balbaert/the_way_to_jai examples/51/51.2_game_of_life_gui.jai:237
[34]: @jblow-stream-2021-03-25-re-gains-day 1:10:18
[35]: @jblow-stream-2021-03-25-re-gains-day 2:57:04
[36]: @reddit-2025-05-19-why-dont-jai-users-share-their-mt38wxd
[37]: @jblow-stream-2020-06-22-game-programming-animation-related-stuff-7 1:47:08
[38]: @jblow-stream-2020-06-22-game-programming-animation-related-stuff-7 1:44:07
[39]: @valigo-2026-05-19-world-not-ready-jai 0:02:49
[40]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays 0:12:48
