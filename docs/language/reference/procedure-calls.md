# Procedure calls

Calling procedures: call syntax, resolution and evaluation.

## Call syntax

A call is written as a procedure name followed by parentheses. [@reddit-2026-11-11-sell-me-jai-19shfl0t9dx36]

```jai
my_func()
```

The same syntax can also expand a macro or instantiate a struct with arguments. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 1:27:34]

## Parsing

The parser records a name followed by an argument list in parentheses as a call-like expression without deciding whether it is a struct invocation or a procedure call, and the compiler makes that determination later, once the name's meaning is known. [@jblow-clips-2026-10-19-why-cs-typedef-makes-parsing-harder, 0:10:13] [@jblow-clips-2026-10-19-why-cs-typedef-makes-parsing-harder, 0:10:25]

## Resolution

### Lookup and generation

A call's name is looked up among compiled procedures, and the call is generated once a matching procedure is found. [@tsoding-daily-2021-06-03-what-functions-actually-compile, 1:56:07] The compiler does not generate a call until the type of the called procedure is known. [@jblow-stream-2021-03-21-morning-compiler-programming, 0:46:30] Type-checking a call whose argument types depend on modified types requires the template procedure to be fully compiled first. [@jblow-2015-04-09-rewriting-dependency-system, 0:43:05]

### Overloads and operators

Procedure calls use overload resolution among the procedures in scope that share the call's name. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 2:17:07] A regular call to an overloaded procedure needs no type annotations. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 2:28:46] Resolving a call can involve choosing among overloaded operators and instantiating polymorphic procedures. [@jblow-clips-2026-10-24-hidden-cost-sharing-compilers-syntax-tree, 0:15:19] For a basic math operation, which procedure is called is determined at compile time. [@jblow-2018-01-13-libraries-discussion, 1:06:02]

## Evaluation

Code in a procedure does not run unless the procedure is called. [@jblow-stream-2020-06-22-programming-player-turning-transaction-system-2, 0:47:15] A call may appear only within a procedure body. [@tsoding-daily-2022-06-21-trying-jai-language-first-time, 1:18:53] A declaration or assignment may take a procedure call on its right-hand side. [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 2:01:10]

When a call is used as an expression, its value is the first return value of the procedure. [@jblow-stream-2021-06-25-compiler-quality-improvement, 0:35:26] Prefixing a call with `#run` evaluates it at compile time, and the result is its return value. [@judah-2023-04-14-jai-w-judah-001-insert-run, 0:05:51]

The location at which a call was made can be supplied to the called procedure as a parameter. [@tsoding-daily-2024-01-07-you-dont-need-dom, 0:53:34]

## Arguments and errors

A call that leaves out a required argument is a compiler error. [@jblow-2018-09-20-game-engine-programming-animation-graph-features, 0:25:22] An argument of the wrong size can go undetected during a call and be reported during code generation. [@jblow-stream-2021-06-18-bugsnax-involving-polymorphic-structs, 1:24:06]

Passing a pointer to a struct to a parameter that expects the struct itself can dereference the pointer implicitly. [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 2:36:36] The code generator rejects a call through a pointer known to be null, even when the call would run at runtime. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 3:30:16]

## The `procedure of call` expression

Applied to a call, the `procedure of call` expression gives the procedure that the call resolves to, without executing the call. [@jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep, 3:12:42]

```jai
resolved is procedure of call B of five
```

Using a `procedure of call` expression on a name with no matching procedure produces a compiler error, and it needs no additional variable declaration. [@jblow-2018-06-06-compiler-demo-small-features-improvements, 0:52:54] [@jblow-2018-06-06-compiler-demo-small-features-improvements, 0:54:09]

## Procedure use

A procedure counts as used when another procedure calls it directly or stores it in a variable. [@jblow-stream-2020-07-23-programming-lets-compiler-fixing-problems, 0:25:08]
