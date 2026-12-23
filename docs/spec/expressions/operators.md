# Operators and expressions

Operators, precedence, addresses, member access and casts.

## Increment and decrement

The language provides no increment operator spelled `++`, and no decrement operator spelled `--`.[1][2][3]

## Arithmetic

Integer division truncates the result, so eight divided by three is 2 with no fractional part. When one operand is a float, the integer operand is promoted to float, so `8.0 / 3` gives 2.666667. The `%` operator yields the remainder of integer division, so `8 % 3` is 2.[4][5][6][7] An integer `/` or `%` whose divisor is a literal zero is an error.

When a `u8` operand is divided by an `s64` operand, the `u8` operand is widened to `s64` first. The `-` operator checks the signedness of its operands strictly. `*` applied to two numbers gives their product, and a prefix `-` gives the negative of its operand.[8][9][10][11]

### Arithmetic overflow

Runtime arithmetic operations are unchecked by default. The compiler can instrument binary `+`, `-`, and `*` with overflow checks, which stay off unless enabled.[12][13][14]

Overflow checks cover every integer type, back end and supported operation. When a result does not fit its type, the runtime check calls the overflow handler, so adding one to the largest `u8` value is caught. Setting `options.arithmetic_overflow_check` to `.FATAL` makes an arithmetic overflow panic at run time.[15][16][17]

```jai
options.arithmetic_overflow_check = .FATAL;
```

## Strings

The `+` operator is defined for numbers, not for strings. Jai has no string concatenation operator.[18][19]

## Bitwise rotation

The language includes operators for bitwise rotation. A rotation by an amount exceeding the word width is valid.[20][21]

## Binary operators

The operands of a binary operator are type checked as peers against one another, so the literal in `mask & 1` takes its type from `mask`. The compiler can choose an operator's type from the types of its operands.[22][23]

## Comparison

`==` is not generated for structs: comparing two structs needs an `operator ==`, and arrays cannot be compared with `==`.[24][25]

## Logical operators

Boolean operators use short-circuit evaluation. The `||=` operator can short-circuit, so its right side runs only when needed.[26][27][28]

```jai
dragging ||= maybe_drag_ghost(*red_ghost);
```

`!` converts its operand to `bool` and negates it. An overload of `!` that converts a value to a boolean must return `bool`.[29][30]

## Precedence and associativity

Binary operators are left-associative, and none is right-associative. Parentheses override the default grouping, since the enclosed expression is evaluated first.[31][32]

Division groups before subtraction, so `count/2 - 1` has the same value as `(count/2) - 1`. Parentheses change the grouping, so `count/(2 - 1)` evaluates the subtraction first.[33]

```jai
count := 10;
print("%\n", count/2 - 1);   // => 4
print("%\n", (count/2) - 1); // => 4
print("%\n", count/(2 - 1)); // => 10
```

In `position.x - sprite.anchor.x * sprite.width * abs(sprite.scale.x)`, the multiplications take place before the subtraction. In an expression that mixes `&&` and `||`, each `&&` pair groups first, and then the `||` combines those groups.[34][35]

## Addresses and pointers

`*x` is the address of `x`. In a type, the star makes a pointer type, as in `*int`, so a pointer declaration reads the same way as an expression.[36][37][38]

The address of a field inside a global struct, or inside a struct literal, is a compile-time constant pointer.[39]

Numeric operations apply to pointers. An integer and a pointer can be added in either order, with the same result; an integer cannot have a pointer subtracted from it. The older prefix dereference `<<p` still works and is reported as deprecated; write `p.*`.[40][41]

## Constant expressions

Constant expressions are evaluated at compile time. A unary or binary operation on constants produces a constant, so `3 + 5` is equivalent to `8`. Pointer addition or subtraction with a constant is itself constant.[42][43][44][45]

## Member access and subscripts

The `.` operator accesses struct members. Member access through a pointer uses the same operator, since Jai has no separate arrow operator. The dot operator also applies to namespaces. An enum value can be used as an array subscript.[46][47][48][49]

## Casts

A `*Bar` converts to a `*Foo` when `Bar` has an `#as` member of type `Foo`.[50] A `cast` expression binds more loosely than a bit shift and more loosely than `&`, so `cast(u8) x >> 2` shifts first.[50][51][52]

## Context modifier

`,,` in an argument list changes the context for the duration of the call, as in `f(,, thread_index = 7)`. No variable can be declared there. Comma modifiers on operators, such as the one in `>>,logical`, are built in, and programs cannot define them. The left side of a comma-separated assignment may be any assignable expression, such as an array element.[53][54][55][56]

## Operator overloading

Programs can declare their own operators. The parser resolves each operator token as either prefix or infix and chooses the operator to match. Each operator is lowered to a call of a procedure.[57][58][59]

When no `operator *=` exists, `a *= b` uses `operator *` and then assigns the result. Using `*` on a type that has no such definition is a compile error.[60][61]

`#symmetric` after the parameter list of an operator declaration lets the two operands be given in either order. A binary `+` for a struct is defined with an operator declaration, and mismatched argument types for it are an error.[62][63][64][65]

An early demo shows a named infix operator written between single quotes, as in `a 'dot' b`; the language does not have it. The assignment operator `=` and `operator .` cannot be overloaded.[66][67][68][69]

An overloaded operator may be polymorphic, and its result type may be computed with `#run`, as in the declaration below, which fixes the unit of a product at compile time.[70]

```jai
operator* :: (a: $Q1/Quantity, b: $Q2/Quantity) -> Quantity(#run Q1.UNIT+Q2.UNIT)
```

## Errors

An unsupported binary operator is reported by the compiler as an error. A declaration placed as the right operand of a binary operator is a parse error.[71][72]

At file scope, an expression that is neither a declaration nor one of certain directives is an error.[73][74]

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
[12]: @jblow-stream-2023-09-01-morning-compiler 0:44:45
[13]: @jblow-stream-2023-09-02-i-hate-x86-instruction-encoding 3:14:48
[14]: @jblow-stream-2023-09-02-going-over-sokoban-looking-arithmetic-overflows 1:07:15
[15]: @jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night 0:20:55
[16]: @jblow-stream-2023-09-01-morning-compiler 2:32:46
[17]: @jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night 0:31:14
[18]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:29:44
[19]: @jblow-stream-2019-01-29-super-stream-sunday-launcher-box 1:47:12
[20]: @jblow-stream-2020-07-23-programming-night-time-compiler-programming 2:37:21
[21]: @jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff-dnzhzhzrjq8 0:30:50
[22]: @reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1 98
[23]: @jblow-2015-04-20-hammering-font-code-1-2 0:36:19
[24]: @jblow-2023-05-15-treemap-viewer-part-5 0:01:25
[25]: @jblow-stream-2021-11-13-late-night-compiler-fixprovements 2:07:57
[26]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:05:22
[27]: @jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe 3:34:54
[28]: @jblow-stream-2021-07-28-harvey-dent-can-we-trust-him 2:55:12
[29]: @jblow-stream-2021-03-24-making-gains 2:01:10
[30]: @valentin-ignatev-2026-04-16-ai-jai-future-programming 0:36:31
[31]: @reddit-2024-01-27-leftassociative-exponentiation-1ac8mym
[32]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:38:33
[33]: @ivo-balbaert/the_way_to_jai examples/06/6.3_numbers.jai:84
[34]: @ivo-balbaert/the_way_to_jai examples/35/raylib/extras/sprite.jai:34
[35]: @52gearsent-svg/focus src/langs/common.jai:60
[36]: @jblow-clips-2026-11-20-jonathan-blow-why-cs-declaration-syntax 0:13:35
[37]: @jblow-clips-2026-11-20-jonathan-blow-why-cs-declaration-syntax 0:15:17
[38]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 5:36:43
[39]: @jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep 0:36:01
[40]: @reddit-2025-05-19-why-dont-jai-users-share-their-mt38sf7
[41]: @jblow-clips-2026-02-09-jonathan-blow-metaprogramming 0:04:15
[42]: @jblow-stream-2021-11-12-late-night-compiler-tweaks 0:58:21
[43]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:37:34
[44]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 2:10:36
[45]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:01:19
[46]: @jblow-2015-04-26-char-directive-starting-operator 1:08:48
[47]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 9:12:09
[48]: @jblow-2015-04-26-char-directive-starting-operator 1:09:59
[49]: @jblow-2024-09-16-compiler-q-september-2024 2:05:27
[50]: @valigo-2026-06-16-power-simplicity-jai 0:32:43
[51]: @jblow-stream-2020-12-04-improve-compiler-libraries 5:50:26
[52]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 0:06:40
[53]: @jblow-stream-2025-03-17-documentholio 2:56:42
[54]: @jblow-stream-2020-12-04-game-programming-bard-situation 0:09:32
[55]: @jblow-stream-2020-07-23-programming-ocean-antics 3:50:05
[56]: @jblow-2015-03-10-arguments-return-values 0:35:20
[57]: @jblow-2017-01-29-livestream-hotloaded-variable-tweak-file 2:36:04
[58]: @jblow-stream-2021-06-24-bugsnax-little-old-place-where 0:18:13
[59]: @jblow-2016-08-23-demo-operator-overloading 0:06:03
[60]: @jblow-2016-08-23-demo-operator-overloading 0:11:39
[61]: @jblow-2017-07-30-animation-blending-improvement-1 0:19:26
[62]: @jblow-stream-2021-11-27-blast-processing 0:02:02
[63]: @jblow-stream-2019-01-29-game-engine-programming-animation-stuff 0:27:16
[64]: @tsoding-daily-2024-05-22-this-better-than-templeos 1:34:00
[65]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 6:24:09
[66]: @jblow-2016-08-23-demo-operator-overloading 0:21:20
[67]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2 0:50:44
[68]: @valentin-ignatev-2026-04-16-ai-jai-future-programming 0:36:54
[69]: @jblow-2016-08-23-demo-operator-overloading 0:52:39
[70]: @jblow-stream-2025-03-19-overtime-contingency-protocol 1:17:10
[71]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 1:53:43
[72]: @jblow-stream-2019-01-29-night-time-compiler-crash-fixes 1:42:00
[73]: @jblow-2017-12-20-compiler-debugging-simplification-nov-27-b 0:29:30
[74]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 2:56:13
