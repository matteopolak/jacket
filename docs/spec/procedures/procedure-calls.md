# Procedure calls

Calling procedures: call syntax, resolution and evaluation.

## Call syntax

A call is written as a procedure name followed by parentheses that hold its arguments. The declaration of a procedure takes the form `my_func :: ()`, and a call takes the form `my_func()`, so the two are distinct in source text. The example below shows a call to a procedure with no arguments.[1]

```jai
my_func()
```

## Placement

Calls, along with other imperative expressions, are permitted only within the bodies of procedures. Placing a call anywhere outside a procedure body is an error.[2][3]

## Call-like expressions

A name followed by parenthesised arguments can denote a procedure call, a macro invocation, or the instantiation of a struct type. The parser records such an expression without deciding which of these it is. The compiler can settle the question later, once it knows what the name refers to. At the end of parsing, the compiler may still be unable to tell a struct invocation from a procedure call.[4][5][6][7]

## Resolution

The compiler resolves a call by searching for its name among compiled procedures, and it generates the call once a matching procedure is found. When several procedures visible at the call share a name, the compiler performs overload resolution among them. Calling an overloaded procedure in the ordinary way requires no type annotations. Resolution may involve overloaded operators and polymorphic procedures. For a simple arithmetic operation, the procedure that is called is fixed at compile time.[8][9][10][11][12]

## Evaluation

A procedure's behaviour does not take place unless the procedure is called. A procedure counts as used once a second procedure invokes it directly, or stores it in a variable.[13][14]

When a call is used in an expression, its value is the procedure's first return value. A declaration or assignment may take a procedure call as its right-hand side.[15][16]

## Compile-time calls

A function call prefixed with `#run` is evaluated at compile time. The expression yields the value returned by the procedure.[17]

## Argument passing

When a procedure accepts a struct value, passing a pointer to that struct can cause an implicit dereference, and a pointer to a `Format` struct is implicitly dereferenced when handed to a procedure taking that struct.[18][19]

## The `#procedure_of_call` directive

`#procedure_of_call`, applied to a call expression, resolves the call to the procedure it would run, without running it. Applying it to a name that does not exist is a compiler error.[20][21][22]

```jai
resolved :: #procedure_of_call combine("a", "b");
```

## Errors

A call that leaves out a required argument is an error. The compiler can report a call that did not match. A call through a pointer that the compiler knows to be null is rejected during code generation, even when the call would otherwise run at runtime.[23][24][25]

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
[12]: @jblow-2018-01-13-libraries-discussion 1:06:02
[13]: @jblow-stream-2020-06-22-programming-player-turning-transaction-system-2 0:47:15
[14]: @jblow-stream-2020-07-23-programming-lets-compiler-fixing-problems 0:25:08
[15]: @jblow-stream-2021-06-25-compiler-quality-improvement 0:35:26
[16]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 2:01:10
[17]: @judah-2023-04-14-jai-w-judah-001-insert-run 0:05:51
[18]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 2:36:36
[19]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 2:38:50
[20]: @jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep 3:12:42
[21]: @jblow-2018-06-06-compiler-demo-small-features-improvements 0:54:09
[22]: @jblow-2018-06-06-compiler-demo-small-features-improvements 0:52:54
[23]: @jblow-2018-09-20-game-engine-programming-animation-graph-features 0:25:22
[24]: @jblow-stream-2019-01-29-new-years-streamve-compiler-programming 2:51:12
[25]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 3:30:16
