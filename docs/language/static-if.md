# Static if

Compile-time `#if`.

## Definition

A `static if` is a statement whose condition is a compile-time value, and it includes or excludes code based on that value. The `#if` directive tests its condition during compilation. Unlike C preprocessor substitution, the construct works on program structure rather than on text. [@jblow-stream-2021-03-21-compiler-programming, 1:38:47] [@jblow-stream-2019-01-29-compiler-programming-6, 1:09:36] [@jblow-stream-2025-03-05-finishing-reading-this-long-article-then, 0:50:09] [@valigo-2025-02-03-jai-programming-hunting-bugs-my-gaming, 3:18:47] [@jblow-2019-07-27-compiler-progress-report-july-2019, 0:08:53] [@jblow-2017-01-22-demo-renamers-static-if, 1:22:50]

## Conditions

A condition can compare `OS` with an operating-system enum member, such as `.WINDOWS`, and the code is included only when the comparison holds. Two members can be tested together with `||`, as in `OS == .MACOS || OS == .IOS`. A condition can also be a compile-time parameter named directly, as in `#if IS_SIN`. An `#if` can be followed by `else #if` branches that test `.WINDOWS`, then `.LINUX`, then `.MACOS`. The example below shows the opening line of a block that is selected only when `OS` equals `.WINDOWS`. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 5:00:01] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 5:00:29] [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 2:17:01] [@jblow-stream-2022-07-07-bananas-resurrections, 3:21:13] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:16:00]

```jai
#if OS == .WINDOWS {
```

## Scope

A `static if` block opens no scope under the language's rules, although its braces look like one. Its members are spliced into the enclosing scope and are visible there. Name resolution inside the block reaches up to module scope. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 4:18:41] [@raphael-luba-2026-06-17-jai-compiler-bug-smashing-party, 0:21:09] [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 2:20:28] [@jblow-stream-2019-09-04-compiler-restructuration, 1:51:37] [@jblow-stream-2025-03-19-overtime-contingency-protocol, 1:17:24]

## Struct members and overloads

A `static if` may be placed among the members of a struct, and any declarations it includes appear in the struct at the position where the `static if` is written. When it inserts an overload of an existing declaration, the overload takes that same position. Declarations in the block may carry the flag that marks them as inserted by a `static if`, and they may also be exported. The example below shows a struct field that is included only when `OS` equals `.WINDOWS`. [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag, 1:04:51] [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag, 1:05:00] [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag, 1:56:57] [@jblow-stream-2019-01-29-morning-bug-fix, 0:10:16] [@jblow-2018-06-01-livestream-early-morning-bug-fixes-30, 0:07:49] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 2:55:49]

```jai
#if OS == .WINDOWS {
    wgl_window: WglWindow;
}
```

## Excluded code

Code in an excluded branch must still parse, but it need not type-check. A procedure referenced only inside an excluded branch does not have to exist. Once its items have passed through the compilation stages, they are discarded when a scope is rejected. A compile-time if is expected to remove assembly blocks from paths that are not selected, and it can remove a block whose compilation would otherwise fail. [@jblow-stream-2019-01-29-compiler-work-using-improvements, 1:40:48] [@jblow-stream-2019-01-29-compiler-work-using-improvements, 1:40:55] [@jblow-stream-2019-01-29-compiler-programming-3, 0:11:09] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:51:40] [@tsoding-daily-2022-12-14-this-language-created-gamedev-it-shows, 0:51:38]

## Evaluation and restrictions

For a polymorphic procedure, the condition is evaluated as the compiler generates the procedure for a type instantiation. A polymorphic struct's condition is evaluated as the compiler generates that struct. The `static if` adds no runtime overhead; its condition is evaluated when the macro containing it is inserted, so an excluded branch adds nothing at runtime. Placing a `static if` around just one line of a `while` loop body is not allowed. [@jblow-2017-01-22-demo-renamers-static-if, 1:30:12] [@jblow-2017-01-22-demo-renamers-static-if, 1:30:04] [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 0:56:17] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 1:35:00] [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 3:12:48]
