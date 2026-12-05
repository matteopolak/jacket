# Operators and expressions

Operators, precedence and the conditional expression `ifx`.

## Operators the language omits

The language defines neither an increment nor a decrement operator, so `++` and `--` are undefined. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:29:13] [@jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt, 0:46:33]

The language provides no operator that concatenates strings, and `+` is defined for numbers and not for strings. [@jblow-stream-2019-01-29-super-stream-sunday-launcher-box, 1:47:12] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:29:44]

The language has no `round` operation. [@tsoding-daily-2026-07-10-making-adaptable-music-player, 2:16:25]

## Binary operators

Binary operators are type-checked peer to peer. [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 98]

The chosen operator may vary with the types of the operands. [@jblow-2015-04-20-hammering-font-code-1-2, 0:36:19]

The parser resolves each operator token to its unary or binary form and picks the matching operator. [@jblow-stream-2021-06-24-bugsnax-little-old-place-where, 0:18:13]

The parser rejects a declaration placed as the right operand of a binary operator. [@jblow-stream-2019-01-29-night-time-compiler-crash-fixes, 1:42:00]

A binary infix operator may be any identifier written in single quotes and placed between two operands. [@jblow-2016-08-23-demo-operator-overloading, 0:21:20] [@jblow-stream-2019-01-29-big-compiler-refactor, 2:11:28]

A `U8` divided by an `S64` is first widened to `S64` and then divided. [@jblow-stream-2021-03-21-compiler-programming-polymorphisthmus, 0:46:06]

Operands of `-` are checked for signedness strictly by the compiler. [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 2:10:15]

A type mismatch between the two operands of `+` is reported by the compiler. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 6:24:09]

An `==` comparison with a `float64` left operand and an `int` right operand is reported as an error. [@jblow-2017-02-01-game-engine-programming-animation-playback, 1:11:49]

An unsupported binary operator is reported as an error during compilation. [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 1:53:43]

## Operator overloading

Programmers may declare operators of their own. [@jblow-stream-2019-01-29-happy-fun-compiler-bug-time, 1:18:30]

Every operator use is desugared into a procedure call. [@jblow-2016-08-23-demo-operator-overloading, 0:06:03]

An overload of `operator+` for `Quantity` binds `$Q1` from its first operand, takes a second operand of type `Q1`, and returns `Q1`. [@jblow-stream-2025-03-19-overtime-contingency-protocol, 1:17:10]

```jai
operator+ :: (a: $Q1/Quantity, b: Q1) -> Q1 { return .{a.value+b.value}; }
```

With two `Quantity` arguments, the compile-time `operator*` produces a `Quantity` with unit `#run Q1.UNIT+Q2.UNIT`. [@jblow-stream-2025-03-19-overtime-contingency-protocol, 1:17:10]

```jai
operator* :: (a: $Q1/Quantity, b: $Q2/Quantity) -> Quantity(#run Q1.UNIT+Q2.UNIT)
```

Using `operator *` where no overload is defined for the type is a compiler error. [@jblow-2017-07-30-animation-blending-improvement-1, 0:19:26]

Without an `operator *=` definition, the compiler applies `operator *` and then performs an implicit assignment. [@jblow-2016-08-23-demo-operator-overloading, 0:11:39]

An overload of `operator .` or of the `=` assignment is not permitted. [@jblow-2016-08-23-demo-operator-overloading, 0:52:39] [@valentin-ignatev-2026-04-16-ai-jai-future-programming, 0:36:54]

Overloading `operator ()` has not been implemented. [@jblow-2016-08-23-demo-operator-overloading, 0:52:57]

An overload of `operator !` can turn a value into a boolean, and the overload's result must have type `bool`. [@valentin-ignatev-2026-04-16-ai-jai-future-programming, 0:36:31]

Comparing struct or array operands with `==` never calls an overloaded equality operator, and at present the language does not generate `==` for structs automatically. [@jblow-stream-2021-11-13-late-night-compiler-fixprovements, 2:07:57] [@jblow-2023-05-15-treemap-viewer-part-5, 0:01:25]

## Pointers and address-of

Applying `&` to a value yields that value's address. [@jblow-2014-10-31-demo-base-language-compile-time-execution, 0:25:46]

Storage is allocated automatically for certain operands of `&`. [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 0:59:55]

Applying `&` to a field of a global struct, or to a struct literal, yields a pointer that is constant at compile time. [@jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep, 0:36:01]

A unary `*` operator can apply to a type as well as to a value. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 5:36:43]

The former pointer dereference operator is an error. [@jblow-clips-2026-02-09-jonathan-blow-metaprogramming, 0:04:15]

Numeric operations apply to pointers. [@reddit-2025-05-19-why-dont-jai-users-share-their-mt38sf7]

When the pointer is the right operand of a binary `+`, the compiler reports incorrect pointer arithmetic. [@jblow-stream-2021-05-15-bugsnax-from-mailbag, 1:50:34]

Adding a constant to a pointer, or subtracting one from it, yields a constant. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:01:19]

## Member access

Members reached through a pointer are accessed with the dot operator, and the language has no separate arrow operator. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 9:12:09]

A namespace may be dereferenced with the dot operator. [@jblow-2015-04-26-char-directive-starting-operator, 1:09:59]

In `lhs.rhs`, the identifier on the right refers to a struct field, which alone does not make the expression a dereference. [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:55:50]

## Casts

Converting a pointer to `Bar` into a pointer to `Foo` is allowed when `Bar` contains every field of `Foo` as its leading fields. [@valigo-2026-06-16-power-simplicity-jai, 0:32:43]

## Precedence and associativity

Almost all operators are left-associative, and no operator is right-associative. [@reddit-2024-01-27-leftassociative-exponentiation-1ac8mym] [@jblow-2024-01-26-discussion-casey-muratori-about-how-easy, 1:01:56]

The `.` operator is binary and has precedence 10, as the example below shows. [@jblow-2015-04-26-char-directive-starting-operator, 1:08:48]

```jai
x.y
```

Casts bind more loosely than `&` and than bit shifts. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 0:06:40] [@jblow-stream-2020-12-04-improve-compiler-libraries, 5:50:26]

Parentheses override the default evaluation order, so the enclosed subexpressions are computed first. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:38:33]

Parentheses are not required around every subexpression. [@onelivesleft-2021-12-05-advent-code-2021-day-5-jai, 0:46:31]

## Subscripts and the comma operator

An array can be subscripted with an enum value. [@jblow-2024-09-16-compiler-q-september-2024, 2:05:27]

Procedure calls accept the `,,` operator. [@jblow-stream-2025-03-19-macrodata-refinement, 2:08:06]

Inside an argument list, the comma operator changes the context for the duration of that call, as a manual push would. [@jblow-stream-2025-03-17-documentholio, 2:56:42]

Variables cannot be declared within a comma-operator expression. [@jblow-stream-2020-07-23-programming-ocean-antics, 3:50:05]

The language does not let users define comma modifiers for operators. [@jblow-stream-2020-12-04-game-programming-bard-situation, 0:09:32]

## Boolean operators

Boolean operators use short-circuit evaluation. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:05:22]

The `||=` operator evaluates its right-hand side only when that side is needed. [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him, 2:55:12]

```jai
dragging ||= maybe_drag_ghost(*red_ghost);
```

## Rotation operators

The language has bitwise rotation operators, which three back ends implement and which the parser and type checker support. [@jblow-stream-2020-07-23-programming-night-time-compiler-programming, 2:37:21] [@jblow-stream-2020-07-23-programming-night-time-compiler-programming, 2:37:06]

Rotation operators cannot yet be used in constant expressions. [@jblow-stream-2020-07-23-programming-night-time-compiler-programming, 2:37:01]

Rotations whose amount is larger than the word size are valid. [@jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff-dnzhzhzrjq8, 0:30:50]

## Question mark operator

In expression-value contexts, `?` is meant to act as a binary operator. [@jblow-2015-04-26-char-directive-starting-operator, 1:10:14]

Placing `?` in a type declaration produces a compiler error. [@jblow-2015-04-26-char-directive-starting-operator, 1:10:49]

## Constant expressions

The language guarantees that constant expressions are evaluated at compile time. [@jblow-stream-2021-11-12-late-night-compiler-tweaks, 0:58:21]

An operator applied to constant operands yields a constant. [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:37:34]

## Expression contexts

A type can be read in an expression context or in a type-expression context. [@jblow-2015-04-09-rewriting-dependency-system, 0:40:35]

At file scope, an expression that is neither a declaration nor a permitted directive is rejected as illegal. [@jblow-2017-12-20-compiler-debugging-simplification-nov-27-b, 0:29:30]

A code declaration counts as an expression, and not as a root expression. [@jblow-stream-2021-11-24-delivering-value-people-by-shipping-0, 1:14:25]

Using an imperative expression inside a data scope is reported as a compile error. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 2:56:13]

Code placed in an expression scope is executed at compile time. [@jblow-2015-08-05-demo-bounds-check-here-strings-overloading, 1:21:21]

## Arithmetic overflow

Runtime arithmetic is unchecked by default, and overflow checks are available for the user to enable. [@jblow-stream-2023-09-02-going-over-sokoban-looking-arithmetic-overflows, 1:07:15] [@jblow-stream-2023-09-01-morning-compiler, 0:44:45]

The compiler can add overflow checks to the binary operators `+`, `-`, and `*`. [@jblow-stream-2023-09-02-i-hate-x86-instruction-encoding, 3:14:48]

A run-time check can call the overflow handler when a result exceeds the range of its type. [@jblow-stream-2023-09-01-morning-compiler, 2:32:46]

Adding one to the largest `U8` value overflows. [@jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night, 0:31:14]

Setting `arithmetic_overflow_check` to `.FATAL` makes an arithmetic overflow panic at run time. [@jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night, 0:31:14]

```jai
options.arithmetic_overflow_check = .FATAL;
```
