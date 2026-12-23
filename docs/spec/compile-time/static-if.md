# Static if

Compile-time `#if`.

## Definition

A static if, written `#if`, includes or excludes code based on a compile-time condition. The `#if` directive tests its condition during compilation. Unlike C preprocessor substitution, the construct works on program structure rather than on text.[1][2][3][4][5][6]

## Conditions

A condition can compare `OS` with an operating-system enum member, such as `.WINDOWS`, and the code is included only when the comparison holds. Two members can be tested together with `||`, as in `OS == .MACOS || OS == .IOS`. A condition can also be a compile-time parameter named directly, as in `#if IS_SIN`. An `#if` can be followed by `else #if` branches that test `.WINDOWS`, then `.LINUX`, then `.MACOS`. The example below shows the opening line of a block that is selected only when `OS` equals `.WINDOWS`.[7][8][9][10][11]

```jai
#if OS == .WINDOWS {
    // Windows only.
}
```

## Scope

A `#if` block opens no scope, although its braces look like one. Its declarations are part of the enclosing scope and are visible there.[12][13][14][15]

## Struct members and overloads

A `#if` may be placed among the members of a struct, and any declarations it includes appear in the struct at the position where the `#if` is written. The example below shows a struct field that is included only when `OS` equals `.WINDOWS`.[16][17][18]

```jai
#if OS == .WINDOWS {
    wgl_window: WglWindow;
}
```

## Excluded code

Code in an excluded branch must still parse, but it need not type-check. A procedure referenced only inside an excluded branch does not have to exist. A `#if` also removes `#asm` blocks on paths that are not selected, including a block whose compilation would otherwise fail.[19][20][21][22]

## Evaluation and restrictions

For a polymorphic procedure, the condition is evaluated as the compiler generates the procedure for a type instantiation. A polymorphic struct's condition is evaluated as the compiler generates that struct, and a condition inside a macro is evaluated when the macro is inserted. An excluded branch adds nothing at runtime.[23][24][25][26]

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
[16]: @jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag 1:04:51
[17]: @jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag 1:05:00
[18]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 2:55:49
[19]: @jblow-stream-2019-01-29-compiler-work-using-improvements 1:40:48
[20]: @jblow-stream-2019-01-29-compiler-work-using-improvements 1:40:55
[21]: @raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation 1:51:40
[22]: @tsoding-daily-2022-12-14-this-language-created-gamedev-it-shows 0:51:38
[23]: @jblow-2017-01-22-demo-renamers-static-if 1:30:12
[24]: @jblow-2017-01-22-demo-renamers-static-if 1:30:04
[25]: @jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math 0:56:17
[26]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 1:35:00
