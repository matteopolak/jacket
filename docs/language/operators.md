# Operators and expressions

Operators, precedence and the conditional expression `ifx`.

## Operator declarations

Programmers may introduce operators of their own. The parser classifies each operator occurrence as unary or binary and selects the matching operator. Operators are lowered to procedure calls, and the compiler can choose an implementation based on the types of the operands. [@jblow-2017-01-29-livestream-hotloaded-variable-tweak-file, 2:36:04] [@jblow-stream-2019-01-29-happy-fun-compiler-bug-time, 1:18:30] [@jblow-2016-08-23-demo-operator-overloading, 0:06:03] [@jblow-2015-04-20-hammering-font-code-1-2, 0:36:19] [@jblow-2016-08-23-demo-operator-overloading, 0:29:49]

## Named infix operators

An arbitrary identifier can be used as an infix operator once it is quoted in the required way. A named infix operator takes a single tick in its syntax. A binary infix operator may also be written as an operator name in single quotes between its two operands. [@jblow-stream-2019-01-29-big-compiler-refactor, 2:11:28] [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2, 0:50:44] [@jblow-2016-08-23-demo-operator-overloading, 0:21:20]

## Operand checks

Binary operators check their operands peer to peer, so the literal in `mask = 1` is checked against the type of `mask`. Division with a `U8` and an `S64` operand implicitly upcasts the `U8` operand to `S64` before dividing. For the minus operator, the compiler checks the signedness of the operands strictly. A binary operator that the compiler does not support is reported as an error, and a mismatch between the arguments of `operator +` is reported as an error. A declaration cannot be the right operand of a binary operator, and the parser reports an error when one appears. [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 98] [@jblow-stream-2021-03-21-compiler-programming-polymorphisthmus, 0:46:06] [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 2:10:15] [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 1:53:43] [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 6:24:09] [@jblow-stream-2019-01-29-night-time-compiler-crash-fixes, 1:42:00]

## Operator overloading

The compile-time `operator*` derives the unit of its returned `Quantity` from the types of both operands. An overloaded `operator +` declaration may take `#symmetric` after its parameter list. An overloaded operator may take a type parameter, and its return type may be that same parameter. [@jblow-stream-2025-03-19-overtime-contingency-protocol, 1:17:10] [@jblow-stream-2021-11-27-blast-processing, 0:02:02]

```jai
operator+ :: (a: $Q1/Quantity, b: Q1) -> Q1 { return .{a.value+b.value}; }
```

Overloading the assignment operator `=` is not permitted, and the compiler does not allow overloading the dot operator. Overloading `operator ()` has no implementation at present. Code that uses an `operator *` overload for a type without one is reported as an error. [@valentin-ignatev-2026-04-16-ai-jai-future-programming, 0:36:54] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 0:36:40] [@jblow-2016-08-23-demo-operator-overloading, 0:52:39] [@jblow-2016-08-23-demo-operator-overloading, 0:52:57] [@jblow-2017-07-30-animation-blending-improvement-1, 0:19:26]

## Assignment operators

Without a user definition of `operator *=`, the compiler falls back to `operator *` and then an implicit assignment. The compound `||=` evaluates its right-hand expression only when the left side requires it. [@jblow-2016-08-23-demo-operator-overloading, 0:11:39] [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him, 2:55:12]

```jai
dragging ||= maybe_drag_ghost(*red_ghost);
```

## Arithmetic

Runtime arithmetic is unchecked by default, and overflow checks for binary `+`, `-` and `*` are disabled by default and can be enabled in the compiler. With checks on, generated code tests results at run time and invokes the overflow handler once a value exceeds its type. Overflow detection applies to all types, back ends and supported operations. Assigning `.FATAL` to `options.arithmetic_overflow_check` makes an arithmetic overflow panic at run time. [@jblow-stream-2023-09-01-morning-compiler, 0:44:45] [@jblow-stream-2023-09-02-going-over-sokoban-looking-arithmetic-overflows, 1:07:15] [@jblow-stream-2023-09-02-i-hate-x86-instruction-encoding, 3:14:48] [@jblow-stream-2023-09-01-morning-compiler, 2:32:46] [@jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night, 0:20:55] [@jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night, 0:31:14]

```jai
options.arithmetic_overflow_check = .FATAL;
```

## Addition, concatenation and increment

The addition operator applies to numbers and does not apply to strings. Jai has no string concatenation operator. Jai has no increment operator and no decrement operator, so `++` and `--` are not part of the language. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:29:44] [@jblow-stream-2019-01-29-super-stream-sunday-launcher-box, 1:47:12] [@jblow-2018-02-05-super-stream-sunday-launcher-box-2, 1:44:06] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:29:13] [@jblow-stream-2019-01-29-compiler-work-yp3me4lzeik, 2:13:08] [@jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt, 0:46:33]

## Equality

The language does not generate `==` for structs: comparing two structs needs an `operator ==` for them, and without one it is an error. Arrays cannot be compared with `==` at all. [@jblow-stream-2021-11-13-late-night-compiler-fixprovements, 2:07:57] [@jblow-2023-05-15-treemap-viewer-part-5, 0:01:25] [@jblow-2017-02-01-game-engine-programming-animation-playback, 1:11:49]

## Boolean and logical operators

Boolean operators use short-circuit evaluation. Logical operators test each operand for truth on its own. `!` tests a number, a pointer or a string directly, with no cast to `bool`. An overloaded `!` may turn a struct into a boolean, and the overload's return type must be `bool`. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:05:22] [@jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe, 3:34:54] [@jblow-stream-2021-03-24-making-gains, 2:01:10] [@valentin-ignatev-2026-04-16-ai-jai-future-programming, 0:36:31]

## Rotations

The language provides bitwise rotate operators. A rotation is valid when its amount exceeds the word size. [@jblow-stream-2020-07-23-programming-night-time-compiler-programming, 2:37:21] [@jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff-dnzhzhzrjq8, 0:30:50]

## Constant expressions

Constant expressions are always evaluated at compile time. A unary or binary operator applied to constants yields a constant. [@jblow-stream-2021-11-12-late-night-compiler-tweaks, 0:58:21] [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:37:34] [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 2:10:36]

## Addresses and pointers

Taking an address uses a star attached to the operand, not one attached to the declaration. The compiler supplies storage automatically for some values whose address is taken. Applying the address operator to a field of a global struct, or to a struct literal, gives a pointer that is constant at compile time. [@jblow-clips-2026-11-20-jonathan-blow-why-cs-declaration-syntax, 0:13:35] [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 0:59:55] [@jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep, 0:36:01]

The unary `*` also applies to types, not only to values. The postfix `.*` operator is unary. The older prefix form `<<p` still works but is deprecated and produces a warning; write `p.*`. [@jblow-clips-2026-02-09-jonathan-blow-metaprogramming, 0:04:15] [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 5:36:43] [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 1:05:35]

## Pointer arithmetic and casts

Arithmetic on pointers is supported. Adding or subtracting a constant from a pointer is treated as a constant. A pointer written as the right operand of `+` is rejected as incorrect pointer arithmetic. A pointer to `Bar` converts to a pointer to `Foo` when all of `Foo`'s fields appear first in `Bar`'s struct. [@reddit-2025-05-19-why-dont-jai-users-share-their-mt38sf7] [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:01:19] [@jblow-stream-2021-05-15-bugsnax-from-mailbag, 1:50:34] [@valigo-2026-06-16-power-simplicity-jai, 0:32:43]

## Member access and subscripts

The dot operator reaches members through a pointer, and the language has no separate arrow operator. A dot whose right side is a field name accesses a field and does not by itself make the expression a dereference. The dot operator may be applied to a namespace. Array subscripts accept enum values as indices. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 9:12:09] [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:55:50] [@jblow-2015-04-26-char-directive-starting-operator, 1:09:59] [@jblow-2024-09-16-compiler-q-september-2024, 2:05:27]

## Comma operator

In a comma-separated assignment, each target may be any expression, such as an array element. A variable cannot be declared within the comma operator. Within an argument list, the comma operator sets the context for the duration of the call, the same effect as pushing that context by hand. End users cannot give operators new comma modifiers. [@jblow-2015-03-10-arguments-return-values, 0:35:20] [@jblow-stream-2020-07-23-programming-ocean-antics, 3:50:05] [@jblow-stream-2025-03-17-documentholio, 2:56:42] [@jblow-stream-2020-12-04-game-programming-bard-situation, 0:09:32]

## Precedence and associativity

Almost all operators are left-associative, and the parser has no right-associative operators. Parentheses override the evaluation order, so the enclosed expressions are evaluated first. Parentheses are not required around every subexpression. A cast binds more loosely than a bit shift, and more loosely than `&`. Precedence 10 belongs to the dot operator in its binary form. [@reddit-2024-01-27-leftassociative-exponentiation-1ac8mym] [@jblow-2024-01-26-discussion-casey-muratori-about-how-easy, 1:01:56] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:38:33] [@onelivesleft-2021-12-05-advent-code-2021-day-5-jai, 0:46:31] [@jblow-stream-2020-12-04-improve-compiler-libraries, 5:50:26] [@jblow-2015-04-26-char-directive-starting-operator, 1:08:48]

```jai
x.y
```
