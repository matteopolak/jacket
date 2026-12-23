# Procedure calls

Calling procedures: call syntax, resolution and evaluation.

## Call syntax

A call is written as a procedure name followed by parentheses that hold its arguments. A declaration has the form `my_func :: ()` and a call the form `my_func()`. The example below calls a procedure with no arguments.[1]

```jai
my_func()
```

## Placement

A call statement is allowed only inside a procedure body. At file scope, a call must be part of a declaration's value or be run with `#run`.[2][3]

## Call-like expressions

A name followed by parenthesised arguments can denote a procedure call, a macro invocation or the instantiation of a struct type. The parser records the expression without deciding which, and the compiler settles the question once it knows what the name refers to.[4][5][6][7]

## Resolution

The compiler resolves a call by looking up its name, and when several procedures visible at the call share the name it performs overload resolution. Calling an overloaded procedure needs no type annotations. Resolution also applies to overloaded operators and polymorphic procedures.[8][9][10][11]

## Evaluation

A procedure is used when another procedure calls it or stores it in a variable.[12][13]

When a call is used in an expression, its value is the procedure's first return value. A declaration or assignment may take a procedure call as its right-hand side.[14][15]

## Compile-time calls

A function call prefixed with `#run` is evaluated at compile time. The expression yields the value returned by the procedure.[16]

## Argument passing

When a procedure accepts a struct value, passing a pointer to that struct can cause an implicit dereference, and a pointer to a `Format` struct is implicitly dereferenced when handed to a procedure taking that struct.[17][18]

## The `#procedure_of_call` directive

`#procedure_of_call`, applied to a call expression, resolves the call to the procedure it would run, without running it. Applying it to a name that does not exist is a compiler error.[19][20][21]

```jai
resolved :: #procedure_of_call combine("a", "b");
```

## Errors

A call that leaves out a required argument is an error, and so is a call that matches no procedure.[22][23]

[1]: @reddit-2026-11-11-sell-me-jai-19shfl0t9dx36
[2]: @tsoding-daily-2022-06-21-trying-jai-language-first-time 1:18:53
[3]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:28:32
[4]: @jblow-stream-2020-01-08-programming-compiler-stuff 0:56:56
[5]: @jblow-clips-2026-10-19-why-cs-typedef-makes-parsing-harder 0:10:13
[6]: @jblow-clips-2026-10-19-why-cs-typedef-makes-parsing-harder 0:10:25
[7]: @jblow-stream-2020-06-22-programming-discussion-making-programming 1:14:23
[8]: @tsoding-daily-2021-06-03-what-functions-actually-compile 1:56:07
[9]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 2:17:07
[10]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 2:28:46
[11]: @jblow-clips-2026-10-24-hidden-cost-sharing-compilers-syntax-tree 0:15:19
[12]: @jblow-stream-2020-06-22-programming-player-turning-transaction-system-2 0:47:15
[13]: @jblow-stream-2020-07-23-programming-lets-compiler-fixing-problems 0:25:08
[14]: @jblow-stream-2021-06-25-compiler-quality-improvement 0:35:26
[15]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 2:01:10
[16]: @judah-2023-04-14-jai-w-judah-001-insert-run 0:05:51
[17]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 2:36:36
[18]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 2:38:50
[19]: @jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep 3:12:42
[20]: @jblow-2018-06-06-compiler-demo-small-features-improvements 0:54:09
[21]: @jblow-2018-06-06-compiler-demo-small-features-improvements 0:52:54
[22]: @jblow-2018-09-20-game-engine-programming-animation-graph-features 0:25:22
[23]: @jblow-stream-2019-01-29-new-years-streamve-compiler-programming 2:51:12
