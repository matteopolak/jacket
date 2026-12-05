# Comparison and assignment

Comparison, equality and assignment operators.

## Assignment

### Syntax

The `:=` operator is used for assignment. [@jblow-2023-05-15-treemap-viewer-part-3, 1:50:47]

```jai
new_fill_weight := fill_weight_total + child.size;
```

The `=` operator cannot appear inside an expression and is accepted only at statement level, so the compiler rejects chained assignment. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 3:20:52]

```jai
d[dp + 55] = d[dp + 41] = -t04;
```

The `+=` assignment increments a count by one. [@jblow-stream-2021-10-02-line-must-be-drawn-here-jean, 4:54:00]

```jai
substring count += one
```

### Semantics

Assignment copies memory from the source into the destination. [@jblow-2016-08-23-demo-operator-overloading, 0:52:08]

Assignments do not return a value. [@jblow-stream-2021-03-22-making-gains, 4:17:14]

Declarations and assignments do not have the same effect. [@jblow-2017-12-20-compiler-debugging-simplification-nov-27-c, 1:57:19]

When a comma-separated assignment has a single right-hand value, that value assigns to a scalar without creating an activation record. [@jblow-stream-2019-01-29-compiler-debugging-simplification-2, 0:47:30] That value must be a literal or a constant identifier. [@jblow-stream-2019-01-29-compiler-debugging-simplification-2, 0:29:20]

The form `x, y = y, x` is not supported as a swap. [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 0:48:03]

### Constants

The compiler rejects reassigning a constant and any assignment that reaches through a constant. [@jblow-stream-2019-09-04-learning-design-patterns-webscale-big-data, 2:17:26] [@valigo-2026-05-19-world-not-ready-jai, 0:02:49]

### Arrays

Elements of a compile-time global array can be assigned from code without a dedicated directive. [@jblow-stream-2025-10-03-compiler-chill-gyms4nfzwxg, 2:37:52]

An array built locally can be assigned to a target and cast automatically. [@jblow-stream-2021-04-17-do-things-document-ship, 1:41:20]

### Pointers

A pointer assigned to a value of the pointed-to type is dereferenced automatically. [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:00:23]

Bit-operation assignment operators do not dereference pointers automatically. [@reddit-2025-05-19-why-dont-jai-users-share-their-mt38sf7]

An assignment operator is passed a pointer to the value that is being assigned. [@jblow-2016-08-23-demo-operator-overloading, 0:14:27]

### Register binding in `#asm`

Within `#asm`, `x === c` makes `x` refer to the C register. [@jblow-stream-2022-05-07-late-night-apollo-time, 1:16:20]

```jai
x === c;
```

## Comparison

### Operators and types

A relational comparison, such as greater-than-or-equal, evaluates to a `boolean`. [@tsoding-daily-2021-06-10-proof-that-my-language-turing-complete, 1:33:10]

Values of different types cannot be compared, and the compiler reports a type mismatch, unless both are number types. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:04:08]

Number types of different kinds can be compared. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:04:26]

```jai
1 equals 2 float
```

The compiler does not currently permit comparing arrays with `==`. [@reddit-2025-05-19-why-dont-jai-users-share-their-mt38wxd]

### Strings

Strings are compared with `==` and `!=`, and equality tests whether they are byte-for-byte identical. [@jblow-stream-2021-03-25-re-gains-day, 1:10:18] [@jblow-stream-2019-01-29-compiler-programming-better-procedure-calls-2, 1:29:38]

A string comparison first compares lengths and reads the string data only when the lengths are equal, so strings of different lengths compare unequal. [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 0:20:34] [@jblow-stream-2021-03-25-re-gains-day, 2:57:04]

### Structs

Struct types are equal exactly when they are the same struct. [@jblow-stream-2020-06-22-game-programming-animation-related-stuff-7, 1:47:08]

Comparing two different struct types is reported as an error at compile time. [@jblow-stream-2020-06-22-game-programming-animation-related-stuff-7, 1:44:07]
