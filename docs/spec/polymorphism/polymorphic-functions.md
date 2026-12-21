# Polymorphic functions

Declaring and calling polymorphic functions and routines.

## Compile-time polymorphism

Jai supports compile-time polymorphism. A polymorphic procedure extends an ordinary procedure without being restricted to particular situations. Polymorphism and generics in Jai rest on overload resolution and are tightly bound up with it.[1][2][3]

## Determining polymorphism

The syntax of a procedure does not reveal whether it counts as polymorphic. A function counts as polymorphic when one of its arguments is polymorphic.[4][5]

## Generic parameters

Generics in Jai are not macros. Within a polymorphic procedure, `$T` may stand for the type of parameters and of the result. A procedure parameter may be declared as `$T`, and an `#assert` can narrow T to a chosen set of types.[6][7][8]

```jai
slider :: (_r: Rect, value: *$T, min: T, max: T, theme: *Slider_Theme, prefix := "", suffix := "", identifier: s64 = 0, loc := #caller_location) -> bool {
    #assert (T == float) || (T == float64) || (T == int);
```

## Argument types

A single polymorphic procedure may take `U64` or `S64` arguments. A recursive polymorphic procedure can operate on integer or floating-point types.[9][10]

## Instantiation

Each polymorphic call yields a procedure that is fully specialized, with its type parameters already settled. The instance does not need the optimizer to match a non-polymorphic version. Instances are generated from type-checking requirements, so an argument can force a polymorphic instance for a particular type. A polymorphic procedure may be instantiated for integer, string, struct, and pointer argument types.[11][12][13]

Instantiating a polymorphic function for a type causes its syntax tree to be built again and passed through the pipeline. Each instance is a separate copy, which lets the types inside it be set differently per instantiation. A polymorphic function is handled once per set of arguments, and the result is kept. Calls supplying identical type arguments share one instance, because the compiler removes duplicate instances of polymorphic functions of the normal kind.[14][15][16][17][18]

## Passing polymorphic procedures

A polymorphic procedure can be supplied as an argument to another procedure when the call makes every type determinable. A polymorphic procedure passed to a non-polymorphic procedure is specialized at that point, and its type parameter is settled then.[19][20][21]

## Interchange with non-polymorphic procedures

In Jai, a polymorphic procedure and a non-polymorphic one can stand in for each other. Constants can be folded into a more general signature at compile time, which gives a fully compile-time form of currying.[22][23]

## Restrictions

A type cannot be decided at compile time from a value that is only available at runtime. Resolving a polymorphic procedure may never finish. Code inside a polymorphic procedure gets no bytecode. A non-polymorphic procedure cannot operate on a lambda whose type changes with the size of its captures.[24][25][26][27]

[1]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 0:19:10
[2]: @jblow-2016-05-21-demo-iterators-overloading-x-polymorphism 0:56:10
[3]: @lambdaconf-2024-06-13-interview-jonathan-blow-lambdaconf-2024 0:12:42
[4]: @jblow-2018-05-29-robustness-advanced-polymorphism-cases 1:15:10
[5]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 0:31:08
[6]: @jblow-2014-11-12-namespaces-using-part-1 1:12:50
[7]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:27:36
[8]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him 2:55:06
[9]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line-twqxtf7vfzk 2:14:51
[10]: @jblow-2015-04-02-polymorphic-procedures-part-2 0:28:47
[11]: @jblow-stream-2021-11-30-documentapalooza-day-2 1:46:42
[12]: @jblow-stream-2021-03-24-how-score 0:34:42
[13]: @jblow-2016-05-21-demo-iterators-overloading-x-polymorphism 0:53:37
[14]: @jblow-2020-03-30-discussion-making-programming-language-parsers 2:02:23
[15]: @jblow-stream-2019-01-29-game-engine-programming-animation-control 1:10:11
[16]: @jblow-2016-05-21-q-iterators-overloading-x-polymorphism 0:16:05
[17]: @jblow-2019-08-18-compiler-q-macros-iteration 0:28:24
[18]: @jblow-stream-2020-06-22-morning-compiler-improvement 1:46:00
[19]: @jblow-stream-2019-01-29-compiler-bug-fixin 2:46:25
[20]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 0:33:00
[21]: @jblow-2016-09-01-demo-quick-lambdas-looping-polymorph-solver 0:11:17
[22]: @lambdaconf-2024-06-13-interview-jonathan-blow-lambdaconf-2024 0:13:25
[23]: @lambdaconf-2024-06-13-interview-jonathan-blow-lambdaconf-2024 0:13:16
[24]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line-twqxtf7vfzk 1:29:55
[25]: @jblow-2020-03-30-discussion-making-programming-language-parsers 2:02:42
[26]: @jblow-stream-2019-09-04-compiler-cleanup-patrol 2:03:10
[27]: @x-2020-03-04-1235291894130905088
