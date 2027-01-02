# Procedures

A procedure is what most other languages call a function: a value that takes arguments, runs a body and can return results.

[Declarations](procedure-declarations.md), [parameters and arguments](arguments.md), [returns](returns.md), [procedure types](procedure-types.md), [lambdas](lambdas.md), [inlining](inlining.md) and [overloading](overloading.md) have their own pages.

## Terminology

Jai uses the word procedure for what most other languages call a function. A procedure is a value, every procedure is a lambda, and a declaration binds a name to it. In this usage, a function is a procedure with no side effects.[1][2][3][4][5]

## Declaration

A procedure is declared by writing `::` after its name, and the name then denotes a constant.[6][7][8][9][10] A parameter in a declaration needs a type or a default value, while a procedure type may list parameter types without names.[6][7][8][9][10] Forward references to procedures are allowed within an imperative scope, and a procedure cannot be declared inside an enum.[6][7][8][9][10]

## Procedures in structs

A procedure written inside a struct uses the struct as its namespace. It is an ordinary procedure, not a member function, and Jai structs have no member functions, so its body cannot use the struct's members without an instance, such as one passed as a parameter.[11][12][13] A constant procedure takes no room in instances of the struct that declares it.[14][15][16]

## Parameters

Each procedure accepts compile-time or runtime arguments, and by default is given a context parameter.[17][18]

## Procedure values

A procedure may be passed as an argument to another procedure or assigned to a variable, and an array can contain procedures. Any expression that yields a procedure of the matching type is accepted where a procedure is required.[19][20][21][22]

## Calls

### Call syntax

A call is written as a procedure name followed by parentheses that hold its arguments: a declaration has the form `my_func :: ()` and a call the form `my_func()`.[23]

```jai
my_func()
```

A call statement is allowed only inside a procedure body. At file scope, a call must be part of a declaration's value or be run with `#run`.[24][25]

### Call-like expressions

A name followed by parenthesised arguments can denote a procedure call, a macro invocation or the instantiation of a struct type. The parser records the expression without deciding which, and the compiler settles the question once it knows what the name refers to.[26][27][28][29]

### Resolution

The compiler resolves a call by looking up its name, and when several procedures visible at the call share the name it performs overload resolution. Calling an overloaded procedure needs no type annotations, and resolution also applies to overloaded operators and polymorphic procedures.[30][31][32][33]

### Evaluation

A procedure counts as used when another procedure calls it or stores it in a variable, and taking its address is a use too.[34][35][14][15][16]

When a call is used in an expression, its value is the procedure's first return value. A declaration or assignment may take a procedure call as its right-hand side.[36][37] A pointer passed for a struct value parameter is dereferenced implicitly.[38][39]

### Compile-time calls

A call prefixed with `#run` is evaluated at compile time, and the expression yields the value the procedure returns.[40]

## The `#procedure_of_call` directive

`#procedure_of_call`, applied to a call expression, gives the procedure the call would invoke, without running it. The choice is made at compile time.[41][42][43][44][45] Applying it to a name that does not exist is a compiler error.[43][44][45]

```jai
resolved :: #procedure_of_call combine("a", "b");
```

## Calling convention

`#c_call` gives a procedure the C calling convention.[46]

```jai
low_level_keyboard_proc :: (n_code: s32, wparam: WPARAM, lparam: LPARAM) -> s64 #c_call {
    // ...
}
```

## Errors

A call that leaves out a required argument is an error, and so is a call that matches no procedure.[47][48]

Referring to a value on the stack of another procedure is an error.[14][15][16]

[1]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:26:22
[2]: @jblow-2017-01-25-livestream-compiler-refactoring-cleanup 0:17:37
[3]: @jblow-2017-07-28-checking-print-calls 2:10:01
[4]: @unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics 0:03:56
[5]: @jblow-2015-10-15-demo-self-browsing-code-compiler-message 0:54:16
[6]: @cakez-2023-11-27-i-tried-jai-can-it-replace 0:09:12
[7]: @jblow-stream-2023-07-21-quality-craftsmanship 1:42:06
[8]: @jblow-stream-2019-09-04-compiler-cleanup-patrol 0:38:25
[9]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 4:13:41
[10]: @jblow-stream-2023-02-20-golden-monkeyfest-22 3:14:08
[11]: @episode-7-unions-2026-11-24-learning-jai-programming 0:22:57
[12]: @jblow-stream-2019-09-04-learning-adts-clojure-transpiled-wasm-aws 1:46:47
[13]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 2:12:54
[14]: @jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info 0:42:43
[15]: @tsoding-daily-2022-02-11-automatically-removing-unused-code 0:42:43
[16]: @jblow-stream-2021-11-14-pre-dinner-compiler-fixing 0:20:12
[17]: @jblow-stream-2021-06-07-editing-text-files-2 0:51:51
[18]: @context-free-2022-08-01-context-dynamic-scope-lisp-jai-odin 0:10:13
[19]: @valigo-2026-05-19-world-not-ready-jai 0:05:52
[20]: @jblow-stream-2021-12-10-documenting-continued 1:59:32
[21]: @jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice 1:52:18
[22]: @jblow-2017-01-22-demo-renamers-static-if 0:51:16
[23]: @reddit-2026-11-11-sell-me-jai-19shfl0t9dx36
[24]: @tsoding-daily-2022-06-21-trying-jai-language-first-time 1:18:53
[25]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:28:32
[26]: @jblow-stream-2020-01-08-programming-compiler-stuff 0:56:56
[27]: @jblow-clips-2026-10-19-why-cs-typedef-makes-parsing-harder 0:10:13
[28]: @jblow-clips-2026-10-19-why-cs-typedef-makes-parsing-harder 0:10:25
[29]: @jblow-stream-2020-06-22-programming-discussion-making-programming 1:14:23
[30]: @tsoding-daily-2021-06-03-what-functions-actually-compile 1:56:07
[31]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 2:17:07
[32]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 2:28:46
[33]: @jblow-clips-2026-10-24-hidden-cost-sharing-compilers-syntax-tree 0:15:19
[34]: @jblow-stream-2020-06-22-programming-player-turning-transaction-system-2 0:47:15
[35]: @jblow-stream-2020-07-23-programming-lets-compiler-fixing-problems 0:25:08
[36]: @jblow-stream-2021-06-25-compiler-quality-improvement 0:35:26
[37]: @valigo-2025-10-28-even-amazon-cant-lay-me-off 2:01:10
[38]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 2:36:36
[39]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 2:38:50
[40]: @judah-2023-04-14-jai-w-judah-001-insert-run 0:05:51
[41]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:00:10
[42]: @jblow-stream-2019-01-29-libraries-discussion 1:24:18
[43]: @jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep 3:12:42
[44]: @jblow-2018-06-06-compiler-demo-small-features-improvements 0:54:09
[45]: @jblow-2018-06-06-compiler-demo-small-features-improvements 0:52:54
[46]: @valigo-2025-01-18-jai-game-tools-programming-windows-edition 0:26:25
[47]: @jblow-2018-09-20-game-engine-programming-animation-graph-features 0:25:22
[48]: @jblow-stream-2019-01-29-new-years-streamve-compiler-programming 2:51:12
