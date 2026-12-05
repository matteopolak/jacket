# Comparison and assignment

Comparison, equality and assignment operators.

## Assignment

### Forms

Jai accepts `:=` in assignment position. The statement below assigns the sum of two values to `new_fill_weight`. [@jblow-2023-05-15-treemap-viewer-part-3, 1:50:47]

```jai
new_fill_weight := fill_weight_total + child.size;
```

The `=` operator is valid only as a statement and is not allowed inside an expression. An assignment does not return a value, so its result cannot be used as an operand. The statement below is rejected because it chains two assignments. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 3:20:52] [@jblow-stream-2021-03-22-making-gains, 4:17:14]

```jai
d[dp + 55] = d[dp + 41] = -t04;
```

### Copies and lvalues

An assignment copies one block of memory into another. An array created locally can be copied into a destination with an automatic cast. Attempting to reassign a constant is reported as an error. The compiler reports an invalid lvalue on an assignment's left side, including a large lvalue. Elements of a compile-time global array can be assigned by ordinary code, with no directive needed. [@jblow-2016-08-23-demo-operator-overloading, 0:52:08] [@jblow-stream-2021-04-17-do-things-document-ship, 1:41:20] [@valigo-2026-05-19-world-not-ready-jai, 0:02:49] [@jblow-stream-2021-03-22-sidney-coleman-tuesdays, 0:12:48] [@jblow-stream-2025-10-03-compiler-chill-gyms4nfzwxg, 2:37:52]

### Pointers

A pointer assigned to a destination of its pointee type is dereferenced automatically. Assignment operators for bitwise operations do not dereference pointers automatically. An operator that performs assignment is passed a pointer to the value being assigned. [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:00:23] [@reddit-2025-05-19-why-dont-jai-users-share-their-mt38sf7] [@jblow-2016-08-23-demo-operator-overloading, 0:14:27]

### Compound operators

The `+=` operator is used for compound addition assignment. The statement below adds `run_zigzag` to `n`. [@jblow-stream-rescuing-sidney-coleman-from-purgatory-3, 1:50:00] [@jblow-stream-2021-10-02-line-must-be-drawn-here-jean, 4:54:00]

```jai
n += run_zigzag;
```

### Register binding

Inside `#asm`, the `===` operator binds a variable to a register. The statement below binds `x` to the C register. [@jblow-stream-2022-05-07-late-night-apollo-time, 1:16:20]

```jai
x === c;
```

## Multiple assignment

### Comma-separated assignment

The comma form of assignment is syntax only and adds no runtime cost such as a tuple. Variables that already exist may be listed in the comma form without a colon or type. Every assignment operator, compound ones included, applies to each listed variable. The form `x, y = y, x` is not supported as a swap. [@jblow-2015-03-10-arguments-return-values, 0:33:05] [@jblow-2015-03-10-arguments-return-values, 0:43:29] [@jblow-2015-03-10-arguments-return-values, 0:44:07] [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 0:48:03]

When the right side is a single value, that value may be a literal or a constant identifier. For a scalar target, this form produces no activation record. [@jblow-stream-2019-01-29-compiler-debugging-simplification-2, 0:29:20] [@jblow-stream-2019-01-29-compiler-debugging-simplification-2, 0:47:30]

### Declarations

Two declared names may be bound in one declaration to a single expression that yields two values. The declaration below declares two names of type `float`. [@jblow-stream-2023-07-12-treemap-viewer-part-3, 0:50:04]

```jai
new_width, new_height: float;
```

## Comparison

### Comparison operators

The comparison operators, for example greater-than-or-equal, yield a `boolean`. Values of different types cannot be compared: doing so is a type mismatch error, except for number types, which can be compared with each other. The expression below compares an integer with a float. [@tsoding-daily-2021-06-10-proof-that-my-language-turing-complete, 1:33:10] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:04:08] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:04:26]

```jai
1 equals 2 float
```

### Arrays and structs

Arrays cannot currently be compared with `==`. Two struct types are equal exactly when they are the same struct. At compile time, a comparison between two distinct struct types is reported as an error. [@reddit-2025-05-19-why-dont-jai-users-share-their-mt38wxd] [@jblow-stream-2020-06-22-game-programming-animation-related-stuff-7, 1:47:08] [@jblow-stream-2020-06-22-game-programming-animation-related-stuff-7, 1:44:07]

### Strings

Strings accept the `==` and `!=` binary operators. A comparison of strings checks lengths first, and the data is read only when the lengths are equal. `operator equals` checks whether two strings are identical byte for byte. [@jblow-stream-2021-03-25-re-gains-day, 1:10:18] [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 0:20:34] [@jblow-stream-2019-01-29-compiler-programming-better-procedure-calls-2, 1:29:38] [@jblow-stream-2021-03-25-re-gains-day, 0:29:56]
