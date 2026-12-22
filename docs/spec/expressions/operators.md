# Operators and expressions

Operators, precedence and the conditional expression `ifx`.

## Increment and decrement

The language provides no increment operator spelled `++`, and no decrement operator spelled `--`.[1][2][3]

## Arithmetic

Integer division truncates the result, so eight divided by three is 2 with no fractional part. When one operand is a float, the integer operand is promoted to float, so `8.0 / 3` gives 2.666667. The `%` operator yields the remainder of integer division, so `8 % 3` is 2.[4][5][6][7] An integer `/` or `%` whose divisor is a literal zero is an error.

When a `U8` operand is divided by an `S64` operand, the `U8` operand is widened to `S64` first. The `-` operator checks the signedness of its operands strictly. Applying `*` to two numbers returns their product, and a prefix `-` produces the negative of its operand. Jai has no `round` operation.[8][9][10][11][12]

### Arithmetic overflow

Runtime arithmetic operations are unchecked by default. The compiler can instrument binary `+`, `-`, and `*` with overflow checks, which stay off unless enabled.[13][14][15]

Overflow detection covers every type, every back end, and every supported operation. When a result does not fit its type, the emitted runtime check can call the overflow handler. Adding one to the largest `U8` value overflows. Setting `options.arithmetic_overflow_check` to `.FATAL` makes an arithmetic overflow panic at runtime.[16][17][18]

```jai
options.arithmetic_overflow_check = .FATAL;
```

## Strings

The `+` operator is defined for numbers, not for strings. Jai has no string concatenation operator.[19][20]

## Bitwise rotation

The language includes operators for bitwise rotation. A rotation by an amount exceeding the word width is valid.[21][22]

## Binary operators

The operands of a binary operator are type-checked as peers against one another, so the literal in `mask = 1` is checked against `mask`. The compiler can choose an operator's type from the types of its operands.[23][24]

## Comparison

The compiler reports an error when the left operand of `==` has type `float64` and the right operand has type `int`. The language does not generate `==` for structs automatically. For struct and array operands, the compiler never invokes an overloaded `==`.[25][26][27]

## Logical operators

Boolean operators use short-circuit evaluation. The `||=` operator can short-circuit, so its right side runs only when needed.[28][29][30]

```jai
dragging ||= maybe_drag_ghost(*red_ghost);
```

Applying `not` requires a cast of its operand to `bool`. An overload of `!` that converts a value to a boolean must return `bool`.[31][32]

## Precedence and associativity

Almost all operators are left-associative, and no operator is right-associative. Parentheses override the default grouping, since the enclosed expression is evaluated first. Code does not need parentheses around every subexpression.[33][34][35]

Division groups before subtraction, so `count/2 - 1` has the same value as `(count/2) - 1`. Parentheses change the grouping, so `count/(2 - 1)` evaluates the subtraction first.[36]

```jai
count := 10;
print("%\n", count/2 - 1);   // => 4
print("%\n", (count/2) - 1); // => 4
print("%\n", count/(2 - 1)); // => 10
```

In `position.x - sprite.anchor.x * sprite.width * abs(sprite.scale.x)`, the multiplications take place before the subtraction. In an expression that mixes `&&` and `||`, each `&&` pair groups first, and then the `||` combines those groups.[37][38]

## Addresses and pointers

The address of a value is taken by attaching a star to the expression, and a declaration does not carry that star. Reading a pointer declaration follows the same rules as reading an expression. The unary star is also a type operator, as well as an operator on values.[39][40][41]

The address of a field inside a global struct, or inside a struct literal, is a compile-time constant pointer. For certain values whose address is taken, the compiler allocates storage itself.[42][43]

Numeric operations apply to pointers. A pointer placed as the right operand of a binary `+` is reported as invalid pointer arithmetic. The older pointer dereference operator is an error.[44][45][46]

## Constant expressions

Constant expressions are evaluated at compile time. A unary or binary operation on constants produces a constant, so `3 + 5` is equivalent to `8`. Pointer addition or subtraction with a constant is itself constant. Code inside an expression scope runs at compile time.[47][48][49][50][51]

## Member access and subscripts

The `.` operator is binary and has precedence 10, and it accesses struct members. Member access through a pointer uses the same operator, since Jai has no separate arrow operator. The dot operator can be applied to namespaces. In `lhs.rhs`, the identifier `rhs` names a struct field, and this alone does not make the expression a dereference. Subscripting an array accepts an enum as the index.[52][53][54][55][56]

## Casts

A `Bar` pointer may be converted to a `Foo` pointer if every field of `Foo` sits first in `Bar`. A cast expression binds more loosely than a bit shift and more loosely than `&`.[57][58][59]

## Comma operator

Inside an argument list, the comma operator changes the active context until the call returns, as if the context were pushed by hand. Operators cannot be given user-defined comma modifiers. No variable can be declared within a comma operator. The left side of a comma-separated assignment may be any expression, such as an array element.[60][61][62][63]

## Operator overloading

Programs can declare their own operators. The parser resolves each operator token as either prefix or infix and chooses the operator to match. Each operator is lowered to a call of a procedure.[64][65][66]

When no `operator *=` exists, the compiler applies `operator *` and then an implicit assignment. Using `operator *` on a type that lacks such a definition is a compile error.[67][68]

`#symmetric` may appear after the parameter list of an operator declaration, and the `*` operator overload mechanism is symmetric. A binary `+` for a struct can be defined through an operator declaration. Mismatched argument types for `operator +` are reported as an error.[69][70][71][72]

An operator name enclosed in single quotes may be placed between two operands as an infix operator, and named infix operators are written with a single tick. The assignment operator `=` cannot be overloaded. The compiler rejects overloading `operator .`.[73][74][75][76]

An `operator+` for `Quantity` values accepts two operands of the same `$Q1` type and returns that type. An `operator*` over `Quantity` values yields a `Quantity` whose unit is fixed at compile time as `#run Q1.UNIT+Q2.UNIT`.[77]

```jai
operator* :: (a: $Q1/Quantity, b: $Q2/Quantity) -> Quantity(#run Q1.UNIT+Q2.UNIT)
```

## Errors

An unsupported binary operator is reported by the compiler as an error. A declaration placed as the right operand of a binary operator is a parse error.[78][79]

Top-level expressions that are neither declarations nor certain directives are illegal. Imperative expressions placed in a data scope produce a compile error.[80][81]

[1]: @jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt 0:46:33
[2]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:29:13
[3]: @jblow-stream-2019-01-29-compiler-work-yp3me4lzeik 2:13:08
[4]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:29:05
[5]: @ivo-balbaert/the_way_to_jai examples/06/6.3_numbers.jai:10
[6]: @ivo-balbaert/the_way_to_jai examples/06/6.3_numbers.jai:11
[7]: @ivo-balbaert/the_way_to_jai examples/06/6.3_numbers.jai:12
[8]: @jblow-stream-2021-03-21-compiler-programming-polymorphisthmus 0:46:06
[9]: @jblow-stream-2020-01-07-metaprogramming-stuff-2 2:10:15
[10]: @ivo-balbaert/the_way_to_jai examples/35/raylib/raymath.jai:63
[11]: @ivo-balbaert/the_way_to_jai examples/52/52.2_jai_raylib_pong.jai:112
[12]: @tsoding-daily-2026-07-10-making-adaptable-music-player 2:16:25
[13]: @jblow-stream-2023-09-01-morning-compiler 0:44:45
[14]: @jblow-stream-2023-09-02-i-hate-x86-instruction-encoding 3:14:48
[15]: @jblow-stream-2023-09-02-going-over-sokoban-looking-arithmetic-overflows 1:07:15
[16]: @jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night 0:20:55
[17]: @jblow-stream-2023-09-01-morning-compiler 2:32:46
[18]: @jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night 0:31:14
[19]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:29:44
[20]: @jblow-stream-2019-01-29-super-stream-sunday-launcher-box 1:47:12
[21]: @jblow-stream-2020-07-23-programming-night-time-compiler-programming 2:37:21
[22]: @jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff-dnzhzhzrjq8 0:30:50
[23]: @reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1 98
[24]: @jblow-2015-04-20-hammering-font-code-1-2 0:36:19
[25]: @jblow-2017-02-01-game-engine-programming-animation-playback 1:11:49
[26]: @jblow-2023-05-15-treemap-viewer-part-5 0:01:25
[27]: @jblow-stream-2021-11-13-late-night-compiler-fixprovements 2:07:57
[28]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:05:22
[29]: @jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe 3:34:54
[30]: @jblow-stream-2021-07-28-harvey-dent-can-we-trust-him 2:55:12
[31]: @jblow-stream-2021-03-24-making-gains 2:01:10
[32]: @valentin-ignatev-2026-04-16-ai-jai-future-programming 0:36:31
[33]: @reddit-2024-01-27-leftassociative-exponentiation-1ac8mym
[34]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:38:33
[35]: @onelivesleft-2021-12-05-advent-code-2021-day-5-jai 0:46:31
[36]: @ivo-balbaert/the_way_to_jai examples/06/6.3_numbers.jai:84
[37]: @ivo-balbaert/the_way_to_jai examples/35/raylib/extras/sprite.jai:34
[38]: @52gearsent-svg/focus src/langs/common.jai:60
[39]: @jblow-clips-2026-11-20-jonathan-blow-why-cs-declaration-syntax 0:13:35
[40]: @jblow-clips-2026-11-20-jonathan-blow-why-cs-declaration-syntax 0:15:17
[41]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 5:36:43
[42]: @jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep 0:36:01
[43]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 0:59:55
[44]: @reddit-2025-05-19-why-dont-jai-users-share-their-mt38sf7
[45]: @jblow-stream-2021-05-15-bugsnax-from-mailbag 1:50:34
[46]: @jblow-clips-2026-02-09-jonathan-blow-metaprogramming 0:04:15
[47]: @jblow-stream-2021-11-12-late-night-compiler-tweaks 0:58:21
[48]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:37:34
[49]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 2:10:36
[50]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:01:19
[51]: @jblow-2015-08-05-demo-bounds-check-here-strings-overloading 1:21:21
[52]: @jblow-2015-04-26-char-directive-starting-operator 1:08:48
[53]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 9:12:09
[54]: @jblow-2015-04-26-char-directive-starting-operator 1:09:59
[55]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 0:55:50
[56]: @jblow-2024-09-16-compiler-q-september-2024 2:05:27
[57]: @valigo-2026-06-16-power-simplicity-jai 0:32:43
[58]: @jblow-stream-2020-12-04-improve-compiler-libraries 5:50:26
[59]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 0:06:40
[60]: @jblow-stream-2025-03-17-documentholio 2:56:42
[61]: @jblow-stream-2020-12-04-game-programming-bard-situation 0:09:32
[62]: @jblow-stream-2020-07-23-programming-ocean-antics 3:50:05
[63]: @jblow-2015-03-10-arguments-return-values 0:35:20
[64]: @jblow-2017-01-29-livestream-hotloaded-variable-tweak-file 2:36:04
[65]: @jblow-stream-2021-06-24-bugsnax-little-old-place-where 0:18:13
[66]: @jblow-2016-08-23-demo-operator-overloading 0:06:03
[67]: @jblow-2016-08-23-demo-operator-overloading 0:11:39
[68]: @jblow-2017-07-30-animation-blending-improvement-1 0:19:26
[69]: @jblow-stream-2021-11-27-blast-processing 0:02:02
[70]: @jblow-stream-2019-01-29-game-engine-programming-animation-stuff 0:27:16
[71]: @tsoding-daily-2024-05-22-this-better-than-templeos 1:34:00
[72]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 6:24:09
[73]: @jblow-2016-08-23-demo-operator-overloading 0:21:20
[74]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2 0:50:44
[75]: @valentin-ignatev-2026-04-16-ai-jai-future-programming 0:36:54
[76]: @jblow-2016-08-23-demo-operator-overloading 0:52:39
[77]: @jblow-stream-2025-03-19-overtime-contingency-protocol 1:17:10
[78]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 1:53:43
[79]: @jblow-stream-2019-01-29-night-time-compiler-crash-fixes 1:42:00
[80]: @jblow-2017-12-20-compiler-debugging-simplification-nov-27-b 0:29:30
[81]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 2:56:13
