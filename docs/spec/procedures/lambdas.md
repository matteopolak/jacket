# Lambdas and nested procedures

Anonymous procedures, quick lambdas, nested and local procedures and captures.

## Anonymous procedures

A procedure is either anonymous or non-anonymous. Because anonymous procedures exist, scanning declarations alone cannot locate every procedure in a program. Lambdas, methods and functions each count as procedures.[1][2][3]

A lambda expression may be anonymous, and it can be handed to a procedure as an argument. A declaration can bind a name to a lambda expression, and that name binding is distinct from the anonymous declaration. A block that follows a call cannot currently be used to supply a lambda's body.[4][5][6][7]

## Nested and local procedures

One procedure can be declared within another, and such a nested procedure is visible only inside the procedure that encloses it. Outside its scope, a local procedure is not accessible unless it is exported.[8][9]

## Captures

Anonymous procedures do not capture data automatically. Closing over a variable is not possible in a lambda, and the compiler rejects the attempt with an error.[10][11][7]

The language has no closures. Code that names a variable belonging to an enclosing stack frame produces a compile-time error, and a compile-time `run` procedure that does so is rejected in the same way. Local procedures fall under the same restriction.[12][13][14][15]

A nested procedure may refer to constant variables of an enclosing scope. It has no access to the local variables of the enclosing procedure. Inline functions capture no local variables at present.[16][17][18]

## Lambda scopes and name lookup

A lambda owns four scopes: its body, its return declarations, its argument declarations and its types. These scopes are linked through inheritance. Values baked into a lambda are placed in its types scope.[19][20]

A name used in a lambda body is searched for first in the body scope, and the return scope is passed over. After that, lookup continues through the arguments, then the types, then the enclosing scopes. Names in the return scope are resolved inside return statements.[21][22]

The constants block of a lambda is always contained within a scope. Declaring a polymorph variable within a lambda's block is forbidden.[23][24]

Local variables of a lambda may live on the heap. A value that a lambda returns can refer to the lambda's own scope, and that scope is kept alive while such a value remains alive.[25][26]

## Quick lambdas

A quick lambda is written with the `=>` operator, with the parameters on its left and the body expression (or a block) on its right. A quick lambda is a shorthand for a polymorphic lambda, and the compiler produces its code separately for the type of the argument at every call.[27][28] A block body's result type is that of the first value it returns.

```jai
array_find(test_array, (element) => array_find(element.a, 1));
```

A quick lambda may contain more than one return statement. The compiler does not currently type-check the values given to return in a quick lambda. A quick lambda may appear in a constructor, where it can assign a generated serial number.[29][30][31]

[1]: @jblow-2017-12-20-compiler-debugging-simplification-dec-2 0:20:12
[2]: @jblow-stream-2021-09-16-value 0:23:11
[3]: @jblow-stream-2019-01-29-morning-compiler-work-syntax-tree-location 0:18:03
[4]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8 0:34:56
[5]: @jblow-2017-07-28-checking-print-calls 0:27:46
[6]: @judah-2025-05-13-jai-sessions-json-parser-from-scratch 0:14:12
[7]: @reddit-2023-02-10-transcript-december-2022-qa-j7ycska
[8]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:33:06
[9]: @jblow-stream-2022-03-13-ui-situation-uzs406dpshe 0:48:22
[10]: @jblow-stream-2020-07-23-compiler-pro-gramming-various-operator-stuff-dnzhzhzrjq8 2:43:43
[11]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 2:41:59
[12]: @valigo-2025-10-19-test-runner-from-scratch-advanced 1:36:17
[13]: @jblow-stream-2023-07-12-treemap-viewer-part-3 1:15:09
[14]: @jblow-stream-2019-01-29-compiler-programming-5 0:09:51
[15]: @jblow-2017-01-22-pre-stream-q-before-demo-renamers 0:03:28
[16]: @jblow-stream-2021-11-30-documentapalooza-day-2 3:09:52
[17]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:56:42
[18]: @jblow-stream-2019-09-04-compiler-pro-gramming 4:28:37
[19]: @jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup 2:31:46
[20]: @jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup 2:32:45
[21]: @jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup 2:32:37
[22]: @jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup 2:32:34
[23]: @jblow-stream-2019-01-29-compiler-debugging-simplification-4 0:17:49
[24]: @jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup 1:09:03
[25]: @jblow-stream-2019-01-29-morning-compiler-work-syntax-tree-location 0:18:14
[26]: @jblow-stream-2019-01-29-morning-compiler-work-syntax-tree-location 0:19:34
[27]: @jblow-stream-2021-11-28-delivering-bitter-herb-people 2:18:08
[28]: @jblow-stream-2019-01-29-demo-constructors-destructors 0:47:06
[29]: @jblow-stream-2021-11-28-crank-session-quick-lambda-robustness-maybe 1:48:17
[30]: @jblow-stream-2021-11-28-crank-session-quick-lambda-robustness-maybe 1:48:31
[31]: @jblow-stream-2019-01-29-demo-constructors-destructors 0:47:16
