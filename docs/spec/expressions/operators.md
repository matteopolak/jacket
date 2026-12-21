# Operators and expressions

Operators, precedence and the conditional expression `ifx`.

## Available operators

Increment and decrement operators are absent from the language, so `++` and `--` are not defined. The `+` operator applies to numeric operands and not to strings, and no string concatenation operator exists. The `?` operator is not implemented.[1][2][3][4][5]

## Declaring and overloading operators

Programmers can declare their own operators, and each operator use is rewritten as a call to a procedure. The compiler can select an operator based on the types of its operands. The compiler does not allow overloading `operator .`.[6][7][8][9]

A binary infix operator can be written as an operator name in single quotes placed between its two operands. Arbitrary identifiers can occupy the same infix position when quoted in that way.[10][11]

Operator `*` overloads are symmetric, and an `operator +` declaration may place `#symmetric` after its parameter list. The example shows where `#symmetric` appears in such a declaration.[12][13][14]

```jai
operator + :: (a: Velocity3, b: Position3) #symmetric (
```

## Unary and binary operators

An operator is classed as unary or binary by the parser, which then picks the matching operator. Unary operators do not apply to operations.[15][16][17]

## Precedence, associativity and grouping

Almost all operators are left-associative, and no operator is right-associative. Casts bind less tightly than bit shifts and less tightly than `&`. The unary `-` operator has a precedence chosen to avoid unintuitive, error-prone grouping.[18][19][20][21][22]

Parentheses change evaluation order by forcing the enclosed expression to be evaluated first. Code does not need parentheses around every expression.[23][24]

## Member access and subscripts

Written as `x.y`, the dot is a binary operator whose precedence is 10. It also accesses members through a pointer, and the language has no separate arrow operator. It can be applied to a namespace, and the array subscript operator accepts enum values as indices.[25][26][27][28]

## Casts

A type is recognized in an expression position as well as in a type-expression position. A pointer to `Bar` converts to a pointer to `Foo` if `Bar` begins with every field `Foo` has.[29][30][31]

## Arithmetic

Integer division truncates its quotient. In a division whose operands are `U8` and `S64`, the `U8` operand is converted to `S64` before the division takes place. For the minus operator, the compiler applies a strict signedness check to its operands.[32][33][34]

Binary operators are type-checked peer-to-peer, so a literal can be checked against `mask` when assigning `mask = 1`. Numeric operations apply to pointers. The compiler treats adding a constant to a pointer, or subtracting one, as a constant. A pointer appearing as the right operand of `+` causes the compiler to flag incorrect pointer arithmetic.[35][36][37][38]

Bitwise rotation operators exist in Jai. A rotation whose amount exceeds the word size is valid.[39][40]

## Equality and comparison

No overloaded `==` is invoked for struct or array operands. Jai does not generate `==` for struct types automatically. Comparing a `float64` left operand with an `int` right operand is an error.[41][42][43]

## Boolean and logical operators

Boolean operators short-circuit, so the right operand is evaluated only when the left operand does not determine the result. The compound form `||=` follows the same rule. The example shows a `||=` assignment in which the right-hand call runs only when it is needed.[44][45]

```jai
dragging ||= maybe_drag_ghost(*red_ghost);
```

Logical operators test each operand independently for truth. Using `not` on a value needs a cast to `bool`. When `!` is overloaded to turn a value into a boolean, the result type is required to be `bool`.[46][47][48]

## Assignment and the comma operator

Overloading `=` is not permitted. If `*=` has no definition for a type, the compiler falls back to `*` and then performs an implicit assignment.[49][50][51]

Procedure calls accept the `,,` operator. Inside an argument list, the comma operator changes the context for the call's duration, equivalent to pushing a context manually. A variable declaration is not permitted within the comma operator. Users cannot create additional comma modifiers for operators. On the left of a comma-separated assignment, expressions of any complexity are allowed, including array elements.[52][53][54][55][56]

## Constant expressions

Constant expressions are evaluated at compile time, and the language guarantees this. The sum `3 + 5` is evaluated at compile time, so it stands for the same constant as `8`. An operation on constants, whether unary or binary, yields a constant. Rotate operators are not usable in constant expressions.[57][58][59][60]

During type checking, the compiler evaluates constant expressions and reduces them, so no code is generated for those that reduce at compile time. Code placed in an expression scope executes during compilation.[61][62]

## Addresses and pointers

A star applied to an expression yields that expression's address, and a star in a declaration does not. A unary star also serves as a type operator, in addition to acting on values. Storage is created automatically by the compiler for certain values when their address is taken.[63][64][65]

The earlier unary dereference operator for pointers is an error. A pointer to a global struct's member, or to a struct literal, is a compile-time constant.[66][67]

## Arithmetic overflow

Runtime arithmetic operations are not checked by default. Overflow checking can be turned on, and when it is, the compiler instruments binary `+`, `-` and `*`. The emitted check may call the overflow handler whenever a result cannot be represented in the type. Overflow detection applies to every type, every back end, and every supported operation.[68][69][70][71][72]

Assigning `.FATAL` to `arithmetic_overflow_check` makes an overflow panic during program execution. The example shows the assignment that enables this.[73]

```jai
options.arithmetic_overflow_check = .FATAL;
```

An unsigned 8-bit value at its highest overflows when one is added to it. The example shows the addition that produces this overflow.[73]

```jai
x := highest + 1;
```

## Errors

A declaration used as the right operand of a binary operator is a parse error. A code declaration is classed as an expression rather than a root expression. Except for declarations and certain directives, a top-level expression is rejected as illegal.[74][75][76]

An imperative expression placed in a data scope is an error. A binary operator that the compiler does not support is an error. Passing mismatched argument types to `+` is an error. An `operator *` overload used on a type where none is defined is an error.[77][78][79][80]

[1]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:29:13
[2]: @jblow-stream-2019-01-29-compiler-work-yp3me4lzeik 2:13:08
[3]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:29:44
[4]: @jblow-stream-2019-01-29-super-stream-sunday-launcher-box 1:47:12
[5]: @jblow-stream-2019-10-01-dank-compiler-improvement-memes 4:18:21
[6]: @jblow-stream-2019-01-29-happy-fun-compiler-bug-time 1:18:30
[7]: @jblow-2016-08-23-demo-operator-overloading 0:06:03
[8]: @jblow-2015-04-20-hammering-font-code-1-2 0:36:19
[9]: @jblow-2016-08-23-demo-operator-overloading 0:52:39
[10]: @jblow-2016-08-23-demo-operator-overloading 0:21:20
[11]: @jblow-stream-2019-01-29-big-compiler-refactor 2:11:28
[12]: @tsoding-daily-2024-05-22-this-better-than-templeos 1:34:00
[13]: @jblow-stream-2019-01-29-game-engine-programming-animation-stuff 0:27:16
[14]: @jblow-stream-2021-11-27-blast-processing 0:02:02
[15]: @jblow-stream-2021-06-24-bugsnax-little-old-place-where 0:18:13
[16]: @jblow-2016-08-23-demo-operator-overloading 0:29:49
[17]: @jblow-stream-2021-08-02-harvey-dent-can-we-trust-him 0:59:47
[18]: @reddit-2024-01-27-leftassociative-exponentiation-1ac8mym
[19]: @jblow-2024-01-26-discussion-casey-muratori-about-how-easy 1:01:56
[20]: @jblow-stream-2020-12-04-improve-compiler-libraries 5:50:26
[21]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 0:06:40
[22]: @jblow-stream-rescuing-sidney-coleman-from-purgatory-3 2:47:12
[23]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:38:33
[24]: @onelivesleft-2021-12-05-advent-code-2021-day-5-jai 0:46:31
[25]: @jblow-2015-04-26-char-directive-starting-operator 1:08:48
[26]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 9:12:09
[27]: @jblow-2015-04-26-char-directive-starting-operator 1:09:59
[28]: @jblow-2024-09-16-compiler-q-september-2024 2:05:27
[29]: @jblow-2015-04-09-rewriting-dependency-system 0:40:35
[30]: @valigo-2026-06-16-power-simplicity-jai 0:32:43
[31]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 1:01:31
[32]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:29:05
[33]: @jblow-stream-2021-03-21-compiler-programming-polymorphisthmus 0:46:06
[34]: @jblow-stream-2020-01-07-metaprogramming-stuff-2 2:10:15
[35]: @reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1 98
[36]: @reddit-2025-05-19-why-dont-jai-users-share-their-mt38sf7
[37]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:01:19
[38]: @jblow-stream-2021-05-15-bugsnax-from-mailbag 1:50:34
[39]: @jblow-stream-2020-07-23-programming-night-time-compiler-programming 2:37:21
[40]: @jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff-dnzhzhzrjq8 0:30:50
[41]: @jblow-stream-2021-11-13-late-night-compiler-fixprovements 2:07:57
[42]: @jblow-2023-05-15-treemap-viewer-part-5 0:01:25
[43]: @jblow-2017-02-01-game-engine-programming-animation-playback 1:11:49
[44]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:05:22
[45]: @jblow-stream-2021-07-28-harvey-dent-can-we-trust-him 2:55:12
[46]: @jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe 3:34:54
[47]: @jblow-stream-2021-03-24-making-gains 2:01:10
[48]: @valentin-ignatev-2026-04-16-ai-jai-future-programming 0:36:31
[49]: @valentin-ignatev-2026-04-16-ai-jai-future-programming 0:36:54
[50]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 0:36:40
[51]: @jblow-2016-08-23-demo-operator-overloading 0:11:39
[52]: @jblow-stream-2025-03-19-macrodata-refinement 2:08:06
[53]: @jblow-stream-2025-03-17-documentholio 2:56:42
[54]: @jblow-stream-2020-07-23-programming-ocean-antics 3:50:05
[55]: @jblow-stream-2020-12-04-game-programming-bard-situation 0:09:32
[56]: @jblow-2015-03-10-arguments-return-values 0:35:20
[57]: @jblow-stream-2021-11-12-late-night-compiler-tweaks 0:58:21
[58]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 2:10:36
[59]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:37:34
[60]: @jblow-stream-2020-07-23-programming-night-time-compiler-programming 2:37:01
[61]: @jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep 0:43:29
[62]: @jblow-2015-08-05-demo-bounds-check-here-strings-overloading 1:21:21
[63]: @jblow-clips-2026-11-20-jonathan-blow-why-cs-declaration-syntax 0:13:35
[64]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 5:36:43
[65]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 0:59:55
[66]: @jblow-clips-2026-02-09-jonathan-blow-metaprogramming 0:04:15
[67]: @jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep 0:36:01
[68]: @jblow-stream-2023-09-01-morning-compiler 0:44:45
[69]: @jblow-stream-2023-09-02-going-over-sokoban-looking-arithmetic-overflows 1:07:15
[70]: @jblow-stream-2023-09-02-i-hate-x86-instruction-encoding 3:14:48
[71]: @jblow-stream-2023-09-01-morning-compiler 2:32:46
[72]: @jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night 0:20:55
[73]: @jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night 0:31:14
[74]: @jblow-stream-2019-01-29-night-time-compiler-crash-fixes 1:42:00
[75]: @jblow-stream-2021-11-24-delivering-value-people-by-shipping-0 1:14:25
[76]: @jblow-2017-12-20-compiler-debugging-simplification-nov-27-b 0:29:30
[77]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 2:56:13
[78]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 1:53:43
[79]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 6:24:09
[80]: @jblow-2017-07-30-animation-blending-improvement-1 0:19:26
