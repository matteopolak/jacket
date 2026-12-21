# Comparison and assignment

Comparison, equality and assignment operators.

## Assignment

### Statement form

An assignment is a statement. It may also be the value of another assignment, and it may be written in parentheses inside an expression. The inner assignment (plain or compound, such as `+=` or `<<=`) runs first, and its value is the target's new value. The target is evaluated once. Chains group to the right.

```jai
d[dp + 55] = d[dp + 41] = -t04;
end = p += 1;
q = -(r = s);
```

### Assignment operators

Jai supports `:=` for assignment. The `+=` operator can increment a variable by one. The example below assigns the sum of `fill_weight_total` and `child.size` to `new_fill_weight` using `:=`.[1][2]

```jai
new_fill_weight := fill_weight_total + child.size;
```

### Assignment semantics

Assignment copies memory from the source to the destination. A locally created array can be assigned to a destination with an automatic cast. Code can assign the elements of a compile-time global array, with no dedicated directive.[3][4][5][6]

### Pointers and assignment operators

An assigning operator receives a pointer to the value being assigned. A pointer is not dereferenced automatically: assigning a pointer to a destination of the pointee type is a type mismatch, and the program writes `pointer.*` to read the value.[7][8][9]

### Invalid assignments

The compiler checks the left-hand side of an assignment, and it detects an invalid lvalue regardless of how large that lvalue is. Attempting to reassign a constant produces a compiler error.[10][11]

## Multiple assignment

### Comma-separated form

Comma-separated assignment is syntax only and creates no tuple at runtime. This form is also valid when every name refers to an existing variable and no colon or type is written. It works with every assignment operator, including compound operators, which act on each listed variable.[12][13][14]

### Single right-hand value and swap

A comma-separated assignment whose right-hand side is one value is accepted when that value is a literal or a named constant. Both right-hand values are read before either target is written, so `x, y = y, x` swaps the two variables.[15][16]

## Comparison

### Mixed-type comparison

Comparing values of different types is a type mismatch error, except between number types. The compiler does not accept arrays as operands of `==`. The example below compares an integer with a float, which Jai allows.[17][18][19]

```jai
1 equals 2 float
```

### Strings

Strings support the `==` and `!=` operators. Equality on strings checks whether two strings are byte-for-byte identical. Strings of different lengths compare unequal, and the string data is read only if the lengths are equal.[20][21][22][23]

### Struct types

Two struct types compare equal exactly when they denote one and the same struct, so a second name for a struct equals the original and two distinct structs are unequal even when their fields match.[24][25]

## Inline assembly

### Register binding

In `#asm` code, `x: gpr === c` associates the name `x`, a general-purpose register, with the C register.[26]

```jai
x: gpr === c;
```

[1]: @jblow-2023-05-15-treemap-viewer-part-3 1:50:47
[2]: @jblow-stream-2021-10-02-line-must-be-drawn-here-jean 4:54:00
[3]: @jblow-2016-08-23-demo-operator-overloading 0:52:08
[4]: @jblow-stream-2021-03-22-making-gains 4:17:14
[5]: @jblow-stream-2021-04-17-do-things-document-ship 1:41:20
[6]: @jblow-stream-2025-10-03-compiler-chill 2:37:52
[7]: @jblow-2016-08-23-demo-operator-overloading 0:14:27
[8]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 0:00:23
[9]: @reddit-2025-05-19-why-dont-jai-users-share-their-mt38sf7
[10]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays 0:12:48
[11]: @valigo-2026-05-19-world-not-ready-jai 0:02:49
[12]: @jblow-2015-03-10-arguments-return-values 0:33:05
[13]: @jblow-2015-03-10-arguments-return-values 0:43:29
[14]: @jblow-2015-03-10-arguments-return-values 0:44:07
[15]: @jblow-stream-2019-01-29-compiler-debugging-simplification-2 0:29:20
[16]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 0:48:03
[17]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:04:08
[18]: @reddit-2025-05-19-why-dont-jai-users-share-their-mt38wxd
[19]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:04:26
[20]: @jblow-stream-2021-03-25-re-gains-day 1:10:18
[21]: @jblow-stream-2019-01-29-compiler-programming-better-procedure-calls-2 1:29:38
[22]: @jblow-stream-2021-03-25-re-gains-day 2:57:04
[23]: @jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead 0:20:34
[24]: @jblow-stream-2020-06-22-game-programming-animation-related-stuff-7 1:47:08
[25]: @jblow-stream-2020-06-22-game-programming-animation-related-stuff-7 1:44:07
[26]: @jblow-stream-2022-05-07-late-night-apollo-time 1:16:20
