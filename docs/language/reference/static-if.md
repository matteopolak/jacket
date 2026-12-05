# Static if

Compile-time `#if`.

## Form

The `#if` directive introduces a static if, whose condition is evaluated at compile time. The block it governs is included in the program only when the condition holds. A static if works on the structure of the program rather than its text, unlike the C preprocessor's textual substitution. A static if cannot be placed around a single line inside a `while` loop. [@jblow-stream-2019-01-29-compiler-programming-6, 1:09:36] [@nuno-afonso-2020-01-29-joy-programming-jai-part-9-macros, 0:16:02] [@jblow-2019-07-27-compiler-progress-report-july-2019, 0:08:53] [@jblow-stream-2021-03-21-compiler-programming, 1:38:47] [@jblow-stream-2025-03-05-finishing-reading-this-long-article-then, 0:50:09] [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 3:12:48]

## Conditions

A condition may compare `OS` with an operating-system enum member using `==`. An `else #if` clause may follow a block to test a further condition. A declaration inside a block whose condition tests `OS` against `.WINDOWS` is included only in Windows targets. Two comparisons may be joined with `||`, and the block is included when either comparison holds. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 5:00:01] [@jblow-stream-2022-07-07-bananas-resurrections, 3:21:13] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 5:00:29] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:16:00] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 2:55:49]

```jai
#if OS == .MACOS || OS == .IOS
```

## Compile-time parameters

A static if can test a compile-time parameter directly. Its block is included or omitted based on a value the compiler knows at compile time. If the compiler does not know the value of a Boolean parameter, a branch on that parameter may remain in the output. [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 2:17:01] [@jblow-2017-01-22-demo-renamers-static-if, 1:22:50] [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 0:41:49]

## Evaluation timing

A static if adds no run-time cost, and inside a macro its condition is resolved when the macro is inserted, so an excluded branch adds no run-time cost. Within a polymorphic procedure, the condition is settled separately for each type the procedure is instantiated with, when that procedure is generated. Within a polymorphic struct, the condition is settled when a concrete struct is generated. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 1:35:00] [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 0:56:17] [@jblow-2017-01-22-demo-renamers-static-if, 1:30:12] [@jblow-2017-01-22-demo-renamers-static-if, 1:30:04]

## Scope

A static if uses braces, but its block does not introduce a scope of its own. Declarations and members inside the block are placed in the enclosing scope by default, where they are visible. A name used inside the block can be resolved through to module scope. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 4:18:41] [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 2:20:28] [@raphael-luba-2026-06-17-jai-compiler-bug-smashing-party, 0:21:09] [@jblow-stream-2025-03-19-overtime-contingency-protocol, 1:17:24]

## Declarations and members

Through a static if, declarations can be inserted into data scopes. A declaration that a static if introduces carries a mark recording the static if as its source. A declaration placed within the block may be exported. [@jblow-stream-2019-09-04-compiler-restructuration, 1:51:37] [@jblow-2018-05-29-scope-speedup-part-2, 0:47:53] [@jblow-2018-06-01-livestream-early-morning-bug-fixes-30, 0:07:49] [@jblow-stream-2019-01-29-morning-bug-fix, 0:10:16]

A static if can appear partway through a struct declaration and include declarations at its lexical position. An overload that it adds to an existing declaration is placed at the same position in the struct. [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag, 1:04:51] [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag, 1:05:00] [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag, 1:56:57]

## Excluded code and rejected scopes

Code inside an excluded branch must parse, but it does not have to type-check. A procedure referred to inside an excluded branch does not have to exist. [@jblow-stream-2019-01-29-compiler-work-using-improvements, 1:40:48] [@jblow-stream-2019-01-29-compiler-work-using-improvements, 1:40:55]

If a static if rejects a scope, the compiler discards its items after earlier stages have processed them, so a whole block that would otherwise fail to compile can be removed. The compiler is expected to remove assembly blocks on code paths that a static if does not select. [@jblow-stream-2019-01-29-compiler-programming-3, 0:11:09] [@tsoding-daily-2022-12-14-this-language-created-gamedev-it-shows, 0:51:38] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:51:40]
