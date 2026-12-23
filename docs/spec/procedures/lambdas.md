# Lambdas and nested procedures

Anonymous procedures, quick lambdas, nested and local procedures and captures.

## Anonymous procedures

A procedure may be anonymous. Because anonymous procedures exist, scanning declarations alone cannot find every procedure in a program.[1][2]

An anonymous procedure can be passed to a procedure as an argument, and a declaration can bind a name to it. A block that follows a call cannot be used to supply a lambda's body.[3][4][5][6]

## Nested and local procedures

One procedure can be declared within another, and such a nested procedure is visible only inside the procedure that encloses it.[7][8]

## Captures

Jai has no closures. A lambda or local procedure cannot use a local variable of an enclosing procedure, and the compiler reports an error, also in code run by `#run`. Anonymous procedures capture nothing automatically.[9][10][6][11][12][13][14]

A nested procedure may refer to constants of an enclosing scope. An `inline` procedure captures no local variables either.[15][16][17]

## Quick lambdas

A quick lambda is written with `=>`, with the parameters on its left and the body expression, or a block, on its right. A quick lambda is shorthand for a polymorphic lambda, so the compiler produces its code for each combination of argument types it is called with.[18][19] A block body's result type is that of the first value it returns.

```jai
array_find(test_array, (element) => array_find(element.a, 1));
```

A quick lambda may contain more than one `return` statement, and every returned value must match that type.[20]

[1]: @jblow-2017-12-20-compiler-debugging-simplification-dec-2 0:20:12
[2]: @jblow-stream-2021-09-16-value 0:23:11
[3]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8 0:34:56
[4]: @jblow-2017-07-28-checking-print-calls 0:27:46
[5]: @judah-2025-05-13-jai-sessions-json-parser-from-scratch 0:14:12
[6]: @reddit-2023-02-10-transcript-december-2022-qa-j7ycska
[7]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:33:06
[8]: @jblow-stream-2022-03-13-ui-situation-uzs406dpshe 0:48:22
[9]: @jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff-dnzhzhzrjq8 2:43:43
[10]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 2:41:59
[11]: @valigo-2025-10-19-test-runner-from-scratch-advanced 1:36:17
[12]: @jblow-stream-2023-07-12-treemap-viewer-part-3 1:15:09
[13]: @jblow-stream-2019-01-29-compiler-programming-5 0:09:51
[14]: @jblow-2017-01-22-pre-stream-q-before-demo-renamers 0:03:28
[15]: @jblow-stream-2021-11-30-documentapalooza-day-2 3:09:52
[16]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:56:42
[17]: @jblow-stream-2019-09-04-compiler-pro-gramming 4:28:37
[18]: @jblow-stream-2021-11-28-delivering-bitter-herb-people 2:18:08
[19]: @jblow-stream-2019-01-29-demo-constructors-destructors 0:47:06
[20]: @jblow-stream-2021-11-28-crank-session-quick-lambda-robustness-maybe 1:48:17
