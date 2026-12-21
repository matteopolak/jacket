# Static if

Compile-time `#if`.

## Definition

A `static if` is a statement whose condition is a compile-time value, and it includes or excludes code based on that value. The `#if` directive tests its condition during compilation. Unlike C preprocessor substitution, the construct works on program structure rather than on text.[1][2][3][4][5][6]

## Conditions

A condition can compare `OS` with an operating-system enum member, such as `.WINDOWS`, and the code is included only when the comparison holds. Two members can be tested together with `||`, as in `OS == .MACOS || OS == .IOS`. A condition can also be a compile-time parameter named directly, as in `#if IS_SIN`. An `#if` can be followed by `else #if` branches that test `.WINDOWS`, then `.LINUX`, then `.MACOS`. The example below shows the opening line of a block that is selected only when `OS` equals `.WINDOWS`.[7][8][9][10][11]

```jai
#if OS == .WINDOWS {
```

## Scope

A `static if` block opens no scope under the language's rules, although its braces look like one. Its members are spliced into the enclosing scope and are visible there. Name resolution inside the block reaches up to module scope.[12][13][14][15][16]

## Struct members and overloads

A `static if` may be placed among the members of a struct, and any declarations it includes appear in the struct at the position where the `static if` is written. When it inserts an overload of an existing declaration, the overload takes that same position. Declarations in the block may carry the flag that marks them as inserted by a `static if`, and they may also be exported. The example below shows a struct field that is included only when `OS` equals `.WINDOWS`.[17][18][19][20][21][22]

```jai
#if OS == .WINDOWS {
    wgl_window: WglWindow;
}
```

## Excluded code

Code in an excluded branch must still parse, but it need not type-check. A procedure referenced only inside an excluded branch does not have to exist. Once its items have passed through the compilation stages, they are discarded when a scope is rejected. A compile-time if is expected to remove assembly blocks from paths that are not selected, and it can remove a block whose compilation would otherwise fail.[23][24][25][26][27]

## Evaluation and restrictions

For a polymorphic procedure, the condition is evaluated as the compiler generates the procedure for a type instantiation. A polymorphic struct's condition is evaluated as the compiler generates that struct. The `static if` adds no runtime overhead; its condition is evaluated when the macro containing it is inserted, so an excluded branch adds nothing at runtime. Placing a `static if` around just one line of a `while` loop body is not allowed.[28][29][30][31][32]

[1]: @jblow-stream-2021-03-21-compiler-programming 1:38:47
[2]: @jblow-stream-2019-01-29-compiler-programming-6 1:09:36
[3]: @jblow-stream-2025-03-05-finishing-reading-this-long-article-then 0:50:09
[4]: @valigo-2025-02-03-jai-programming-hunting-bugs-my-gaming 3:18:47
[5]: @jblow-2019-07-27-compiler-progress-report-july-2019 0:08:53
[6]: @jblow-2017-01-22-demo-renamers-static-if 1:22:50
[7]: @raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation 5:00:01
[8]: @raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation 5:00:29
[9]: @jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math 2:17:01
[10]: @jblow-stream-2022-07-07-bananas-resurrections 3:21:13
[11]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 1:16:00
[12]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 4:18:41
[13]: @raphael-luba-2026-06-17-jai-compiler-bug-smashing-party 0:21:09
[14]: @jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen 2:20:28
[15]: @jblow-stream-2019-09-04-compiler-restructuration 1:51:37
[16]: @jblow-stream-2025-03-19-overtime-contingency-protocol 1:17:24
[17]: @jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag 1:04:51
[18]: @jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag 1:05:00
[19]: @jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag 1:56:57
[20]: @jblow-stream-2019-01-29-morning-bug-fix 0:10:16
[21]: @jblow-2018-06-01-livestream-early-morning-bug-fixes-30 0:07:49
[22]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 2:55:49
[23]: @jblow-stream-2019-01-29-compiler-work-using-improvements 1:40:48
[24]: @jblow-stream-2019-01-29-compiler-work-using-improvements 1:40:55
[25]: @jblow-stream-2019-01-29-compiler-programming-3 0:11:09
[26]: @raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation 1:51:40
[27]: @tsoding-daily-2022-12-14-this-language-created-gamedev-it-shows 0:51:38
[28]: @jblow-2017-01-22-demo-renamers-static-if 1:30:12
[29]: @jblow-2017-01-22-demo-renamers-static-if 1:30:04
[30]: @jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math 0:56:17
[31]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 1:35:00
[32]: @jblow-stream-2022-07-28-pressing-keys-computer-keyboard 3:12:48
