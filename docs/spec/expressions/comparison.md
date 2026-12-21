# Comparison and assignment

Comparison, equality and assignment operators.

## Assignment

### Form

`=` is valid only as a statement and cannot be nested inside an expression. An assignment produces no result. Equality `==` is likewise not an expression, and the compiler reports an error when it appears where an expression is required. A chained assignment, in which one `=` is placed inside another, is rejected. The statement below is an example of a chained assignment that the compiler does not accept.[1][2][3]

```jai
d[dp + 55] = d[dp + 41] = -t04;
```

### Meaning and special cases

Declarations do not do the same thing as assignments: assignment performs a memory-to-memory copy of the value into the destination. Assigning a pointer to a destination of its pointee type dereferences the pointer automatically. Bit-op assignment operators do not dereference pointers automatically. An assigning operator receives a pointer to the value it assigns.[4][5][6][7][8]

A locally created array can be assigned to a destination, and the array is converted by an automatic cast. Compile-time global array elements can be assigned by code without a dedicated directive.[9][10]

### Errors

Reassigning a constant is an error reported by the compiler. The compiler also detects an invalid lvalue in an assignment, even when the lvalue is large.[11][12]

## Multiple assignment

A comma-separated assignment assigns to several existing variables, and those variables need no colon or type. The construct is purely syntactic and adds no runtime overhead such as a tuple. A declaration can also bind two variables to the two values produced by a single expression.[13][14][15]

Comma-separated assignment works with every assignment operator, including compound operators, which apply to each listed variable. The form `x, y = y, x` is not supported as a swap.[16][17]

When the right-hand side of a comma-separated assignment is a single value, that value is accepted only when it is a literal or an identifier defined as a constant. Such a single value assigns to a scalar and creates no activation record.[18][19]

## Compound assignment

Compound assignment operators combine the current value of the variable on their left with the right operand and store the result back in that variable. `+=` adds its operand. `*=` multiplies each component of a vector by the operand and stores the product back.[20][21]

## Comparison operators

A comparison such as `>=` produces a `boolean` result. `<` is true only when the left value is below the right, and `>=` is true when the left value is not below the right. `<=` also holds when the two values are equal. `>` is true when the left value is above the right, and neither `<` nor `>` holds when the values are equal. Comparisons are evaluated before `&&` and `||`.[22][23][24][25][26]

## Equality

Comparing values of different types produces a type mismatch error, except that number types may be compared with each other. An integer can be compared with a float, and the integer 1 and the float 1.0 compare equal. `!=` gives true when two values differ. The example below shows `==` giving true for 1 and 1.0.[27][28][29][30]

```jai
print("Are 1 and 1.0 equal? %\n", 1 == 1.0); // => Are 1 and 1.0 equal? true
```

## Type equality

Two struct types compare as equal if and only if they are exactly the same struct. Comparing two different struct types at compile time produces a compile-time error. The compiler does not currently allow arrays to be compared with `==`.[31][32][33]

## String comparison

Strings support the `==` and `!=` binary operators. Strings are judged equal when their lengths match, and unequal when their lengths differ.[34][35]

[1]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 3:20:52
[2]: @jblow-stream-2021-03-22-making-gains 4:17:14
[3]: @jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm 0:43:20
[4]: @jblow-2017-12-20-compiler-debugging-simplification-nov-27-c 1:57:19
[5]: @jblow-2016-08-23-demo-operator-overloading 0:52:08
[6]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 0:00:23
[7]: @reddit-2025-05-19-why-dont-jai-users-share-their-mt38sf7
[8]: @jblow-2016-08-23-demo-operator-overloading 0:14:27
[9]: @jblow-stream-2021-04-17-do-things-document-ship 1:41:20
[10]: @jblow-stream-2025-10-03-compiler-chill 2:37:52
[11]: @valigo-2026-05-19-world-not-ready-jai 0:02:49
[12]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays 0:12:48
[13]: @jblow-2015-03-10-arguments-return-values 0:43:29
[14]: @jblow-2015-03-10-arguments-return-values 0:33:05
[15]: @jblow-stream-2023-07-12-treemap-viewer-part-3 0:50:04
[16]: @jblow-2015-03-10-arguments-return-values 0:44:07
[17]: @jblow-stream-2021-07-11-someday-we-will-have-created-enough 0:48:03
[18]: @jblow-stream-2019-01-29-compiler-debugging-simplification-2 0:29:20
[19]: @jblow-stream-2019-01-29-compiler-debugging-simplification-2 0:47:30
[20]: @jblow-stream-2021-10-02-line-must-be-drawn-here-jean 4:54:00
[21]: @ivo-balbaert/the_way_to_jai examples/17/17.19_parameter_reference.jai:7
[22]: @tsoding-daily-2021-06-10-proof-that-my-language-turing-complete 1:33:10
[23]: @ivo-balbaert/the_way_to_jai examples/51/51.2_game_of_life_gui.jai:237
[24]: @44434241/editool utils.jai:75
[25]: @ivo-balbaert/the_way_to_jai examples/50/50.1_guessing_game_linux.jai:61
[26]: @ivo-balbaert/the_way_to_jai examples/51/51.1_game_of_life.jai:28
[27]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:04:08
[28]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:04:26
[29]: @ivo-balbaert/the_way_to_jai examples/06/6.1_bools.jai:8
[30]: @ivo-balbaert/the_way_to_jai examples/06/6.1_bools.jai:13
[31]: @jblow-stream-2020-06-22-game-programming-animation-related-stuff-7 1:47:08
[32]: @jblow-stream-2020-06-22-game-programming-animation-related-stuff-7 1:44:07
[33]: @reddit-2025-05-19-why-dont-jai-users-share-their-mt38wxd
[34]: @jblow-stream-2021-03-25-re-gains-day 1:10:18
[35]: @jblow-stream-2021-03-25-re-gains-day 2:57:04
