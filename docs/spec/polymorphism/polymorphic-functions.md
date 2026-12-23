# Polymorphic functions

Declaring and calling polymorphic functions and routines.

## Compile-time polymorphism

Jai supports compile-time polymorphism. Polymorphism and generics in Jai rest on overload resolution and are tightly bound up with it.[1][2][3]

## Determining polymorphism

A procedure is polymorphic when one of its arguments is polymorphic, either because it is written with `$` or because its type is a polymorphic struct whose parameters are left unfilled. The second case cannot be told from the syntax alone.[4][5]

## Generic parameters

Generics in Jai are not macros. Within a polymorphic procedure, `$T` may stand for the type of parameters and of the result. A procedure parameter may be declared as `$T`, and an `#assert` can narrow T to a chosen set of types.[6][7][8]

```jai
slider :: (_r: Rect, value: *$T, min: T, max: T, theme: *Slider_Theme, prefix := "", suffix := "", identifier: s64 = 0, loc := #caller_location) -> bool {
    #assert (T == float) || (T == float64) || (T == int);
    // ...
}
```

## Instantiation

Each instance is fully specialized, with its type parameters settled, so it does not need the optimizer to match a hand-written non-polymorphic version. Instances are generated from type-checking requirements, so an argument can force an instance for a particular type.[9][10]

Instantiating a polymorphic function for a type causes its syntax tree to be built again and passed through the pipeline. Each instance is a separate copy, which lets the types inside it be set differently per instantiation. A polymorphic function is handled once per set of arguments, and the result is kept. Calls supplying identical type arguments share one instance, because the compiler removes duplicate instances of polymorphic functions of the normal kind.[11][12][13][14][15]

## Passing polymorphic procedures

A polymorphic procedure can be supplied as an argument to another procedure when the call makes every type determinable. A polymorphic procedure passed to a non-polymorphic procedure is specialized at that point, and its type parameter is settled then.[16][17][18]

## Interchange with non-polymorphic procedures

In Jai, a polymorphic procedure and a non-polymorphic one can stand in for each other. Constants can be folded into a more general signature at compile time, which gives a fully compile-time form of currying.[19][20]

## Restrictions

A type cannot be decided at compile time from a value that is only available at runtime. A polymorphic procedure that has not been instantiated gets no bytecode.[21][22]

[1]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 0:19:10
[2]: @jblow-2016-05-21-demo-iterators-overloading-x-polymorphism 0:56:10
[3]: @lambdaconf-2024-06-13-interview-jonathan-blow-lambdaconf-2024 0:12:42
[4]: @jblow-2018-05-29-robustness-advanced-polymorphism-cases 1:15:10
[5]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 0:31:08
[6]: @jblow-2014-11-12-namespaces-using-part-1 1:12:50
[7]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:27:36
[8]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him 2:55:06
[9]: @jblow-stream-2021-11-30-documentapalooza-day-2 1:46:42
[10]: @jblow-stream-2021-03-24-how-score 0:34:42
[11]: @jblow-2020-03-30-discussion-making-programming-language-parsers 2:02:23
[12]: @jblow-stream-2019-01-29-game-engine-programming-animation-control 1:10:11
[13]: @jblow-2016-05-21-q-iterators-overloading-x-polymorphism 0:16:05
[14]: @jblow-2019-08-18-compiler-q-macros-iteration 0:28:24
[15]: @jblow-stream-2020-06-22-morning-compiler-improvement 1:46:00
[16]: @jblow-stream-2019-01-29-compiler-bug-fixin 2:46:25
[17]: @jblow-stream-2019-01-29-big-structural-change-again-compiler-uh 0:33:00
[18]: @jblow-2016-09-01-demo-quick-lambdas-looping-polymorph-solver 0:11:17
[19]: @lambdaconf-2024-06-13-interview-jonathan-blow-lambdaconf-2024 0:13:25
[20]: @lambdaconf-2024-06-13-interview-jonathan-blow-lambdaconf-2024 0:13:16
[21]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line-twqxtf7vfzk 1:29:55
[22]: @jblow-stream-2019-09-04-compiler-cleanup-patrol 2:03:10
