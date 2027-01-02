# Operators and expressions

The operators act on numbers, booleans, pointers and members, and this page also says how they group in an expression.

[Comparison and assignment](comparison.md), [bitwise operators](bit-operators.md), [casts](../types/casts.md) and [operator overloading](operator-overloading.md) have their own pages.

## Increment and decrement

The language provides no increment operator spelled `++`, and no decrement operator spelled `--`.[1][2][3]

## Arithmetic

The `+` operator is defined for numbers and not for strings, and there is no string concatenation operator.[4][5]

The `/` operator on two integers truncates the result, so eight divided by three is 2 with no fractional part. When one operand is a float, the integer operand is promoted to float, so `8.0 / 3` gives 2.666667. The `%` operator yields the remainder of integer division, so `8 % 3` is 2.[6][7][8][9] An integer `/` or `%` whose divisor is a literal zero is an error.

When a `u8` operand is divided by an `s64` operand, the `u8` operand is widened to `s64` first. The `-` operator checks the signedness of its operands strictly. `*` applied to two numbers gives their product, and a prefix `-` gives the negative of its operand.[10][11][12][13]

### Arithmetic overflow

Runtime arithmetic operations are unchecked by default. The compiler can instrument binary `+`, `-`, and `*` with overflow checks, which stay off unless enabled.[14][15][16]

Overflow checks cover every integer type, back end and supported operation. When a result does not fit its type, the runtime check calls the overflow handler, so adding one to the largest `u8` value is caught. Setting `options.arithmetic_overflow_check` to `.FATAL` makes an arithmetic overflow panic at run time.[17][18][19]

```jai
options.arithmetic_overflow_check = .FATAL;
```

## Rotation

The language includes operators for bitwise rotation, and a rotation by an amount exceeding the word width is valid.[20][21]

## Binary operators

The operands of a binary operator are type checked as peers against one another, so the literal in `mask & 1` takes its type from `mask`. The compiler can choose an operator's type from the types of its operands.[22][23]

## Logical operators

Boolean operators, `&&` and `||` among them, use short-circuit evaluation. The `||=` operator can short-circuit too, so its right side runs only when needed.[24][25][26]

```jai
dragging ||= maybe_drag_ghost(*red_ghost);
```

`!` converts its operand to `bool` and negates it. An overload of `!` that converts a value to a boolean must return `bool`.[27][28]

## Precedence and associativity

Binary operators are left-associative, and none is right-associative. Parentheses override the default grouping, since the enclosed expression is evaluated first.[29][30]

Division groups before subtraction, so `count/2 - 1` has the same value as `(count/2) - 1`, while `count/(2 - 1)` evaluates the subtraction first.[31] The [precedence table](precedence.md) lists which operator groups first, pair by pair.

```jai
count := 10;
print("%\n", count/2 - 1);   // => 4
print("%\n", (count/2) - 1); // => 4
print("%\n", count/(2 - 1)); // => 10
```

In `position.x - sprite.anchor.x * sprite.width * abs(sprite.scale.x)`, the multiplications take place before the subtraction. In an expression that mixes `&&` and `||`, each `&&` pair groups first, and then the `||` combines those groups.[32][33]

Unary bitwise operators, `~` among them, share their precedence with unary minus.[34][35]

The `&` operator binds more tightly than `==`, so in `n & 1 == 0` the `&` is evaluated first and its result is compared with 0; with `n` set to 8, the expression is true. The `<<` operator binds more tightly than `+`, so with `l` at 10 and `h` at 5, `l << 4 + h` yields 165, the sum of 10 shifted left by 4 and 5.[36][37][38]

## Addresses and pointers

`*x` is the address of `x`. In a type, the star makes a pointer type, as in `*int`, so a pointer declaration reads the same way as an expression.[39][40][41]

The address of a field inside a global struct, or inside a struct literal, is a compile-time constant pointer.[42]

Numeric operations apply to pointers. An integer and a pointer can be added in either order, with the same result, but an integer cannot have a pointer subtracted from it. The older prefix dereference `<<p` still works and is reported as deprecated; write `p.*`.[43][44]

## Constant expressions

Constant expressions are evaluated at compile time. A unary or binary operation on constants produces a constant, so `3 + 5` is equivalent to `8`, and adding a constant to a pointer or subtracting one is itself constant.[45][46][47][48]

## Member access and subscripts

The `.` operator accesses struct members. Member access through a pointer uses the same operator, since Jai has no separate arrow operator, and the dot also applies to namespaces. An enum value can be used as an array subscript.[49][50][51][52]

## Context modifier

`,,` in an argument list changes the context for the duration of the call, as in `f(,, thread_index = 7)`, and no variable can be declared there. Comma modifiers on operators, such as the one in `>>,logical`, are built in, and programs cannot define them. The left side of a comma-separated assignment may be any assignable expression, such as an array element.[53][54][55][56]

## Errors

An unsupported binary operator is reported by the compiler as an error. A declaration placed as the right operand of a binary operator is a parse error.[57][58]

At file scope, an expression that is neither a declaration nor one of certain directives is an error.[59][60]

[1]: @jblow-stream-2025-02-27-we-have-been-kicking-compiler-butt 0:46:33
[2]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:29:13
[3]: @jblow-stream-2019-01-29-compiler-work-yp3me4lzeik 2:13:08
[4]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:29:44
[5]: @jblow-stream-2019-01-29-super-stream-sunday-launcher-box 1:47:12
[6]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:29:05
[7]: @ivo-balbaert/the_way_to_jai examples/06/6.3_numbers.jai:10
[8]: @ivo-balbaert/the_way_to_jai examples/06/6.3_numbers.jai:11
[9]: @ivo-balbaert/the_way_to_jai examples/06/6.3_numbers.jai:12
[10]: @jblow-stream-2021-03-21-compiler-programming-polymorphisthmus 0:46:06
[11]: @jblow-stream-2020-01-07-metaprogramming-stuff-2 2:10:15
[12]: @ivo-balbaert/the_way_to_jai examples/35/raylib/raymath.jai:63
[13]: @ivo-balbaert/the_way_to_jai examples/52/52.2_jai_raylib_pong.jai:112
[14]: @jblow-stream-2023-09-01-morning-compiler 0:44:45
[15]: @jblow-stream-2023-09-02-i-hate-x86-instruction-encoding 3:14:48
[16]: @jblow-stream-2023-09-02-going-over-sokoban-looking-arithmetic-overflows 1:07:15
[17]: @jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night 0:20:55
[18]: @jblow-stream-2023-09-01-morning-compiler 2:32:46
[19]: @jblow-stream-2023-09-03-creating-tests-patriotically-tired-late-night 0:31:14
[20]: @jblow-stream-2020-07-23-programming-night-time-compiler-programming 2:37:21
[21]: @jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff-dnzhzhzrjq8 0:30:50
[22]: @reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1 98
[23]: @jblow-2015-04-20-hammering-font-code-1-2 0:36:19
[24]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:05:22
[25]: @jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe 3:34:54
[26]: @jblow-stream-2021-07-28-harvey-dent-can-we-trust-him 2:55:12
[27]: @jblow-stream-2021-03-24-making-gains 2:01:10
[28]: @valentin-ignatev-2026-04-16-ai-jai-future-programming 0:36:31
[29]: @reddit-2024-01-27-leftassociative-exponentiation-1ac8mym
[30]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:38:33
[31]: @ivo-balbaert/the_way_to_jai examples/06/6.3_numbers.jai:84
[32]: @ivo-balbaert/the_way_to_jai examples/35/raylib/extras/sprite.jai:34
[33]: @52gearsent-svg/focus src/langs/common.jai:60
[34]: @jblow-stream-2021-10-24-late-night-compiler-bugsnax 0:42:49
[35]: @gothamor/tokimeki-memorial-english-patch native/src/toolchain/sha256.jai:43
[36]: @ivo-balbaert/the_way_to_jai examples/06/6.4_bitwise.jai:19
[37]: @gmoshkin/log_viewer main.jai:3930
[38]: @44434241/editool main.jai:823
[39]: @jblow-clips-2026-11-20-jonathan-blow-why-cs-declaration-syntax 0:13:35
[40]: @jblow-clips-2026-11-20-jonathan-blow-why-cs-declaration-syntax 0:15:17
[41]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 5:36:43
[42]: @jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep 0:36:01
[43]: @reddit-2025-05-19-why-dont-jai-users-share-their-mt38sf7
[44]: @jblow-clips-2026-02-09-jonathan-blow-metaprogramming 0:04:15
[45]: @jblow-stream-2021-11-12-late-night-compiler-tweaks 0:58:21
[46]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:37:34
[47]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 2:10:36
[48]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 7:01:19
[49]: @jblow-2015-04-26-char-directive-starting-operator 1:08:48
[50]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 9:12:09
[51]: @jblow-2015-04-26-char-directive-starting-operator 1:09:59
[52]: @jblow-2024-09-16-compiler-q-september-2024 2:05:27
[53]: @jblow-stream-2025-03-17-documentholio 2:56:42
[54]: @jblow-stream-2020-12-04-game-programming-bard-situation 0:09:32
[55]: @jblow-stream-2020-07-23-programming-ocean-antics 3:50:05
[56]: @jblow-2015-03-10-arguments-return-values 0:35:20
[57]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 1:53:43
[58]: @jblow-stream-2019-01-29-night-time-compiler-crash-fixes 1:42:00
[59]: @jblow-2017-12-20-compiler-debugging-simplification-nov-27-b 0:29:30
[60]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 2:56:13
