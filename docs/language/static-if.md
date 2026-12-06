# Static if

Compile-time `#if`.

## Syntax

A static if is written with `#if` and is a statement. It is a compile-time conditional that can include or exclude code based on a value known when compiling. Its effect is structural, so it is not a textual substitution in the way the C preprocessor performs one. [@jblow-stream-2019-01-29-compiler-programming-6, 1:09:36] [@jblow-stream-2021-03-21-compiler-programming, 1:38:47] [@jblow-2017-01-22-demo-renamers-static-if, 1:22:50] [@jblow-2019-07-27-compiler-progress-report-july-2019, 0:08:53]

### Conditions

Two comparisons may be joined with `||`, and the condition holds when either one holds. Further branches are attached with `else #if`, and each one tests `OS` against its own enum value. A condition may also be a bare compile-time parameter, and the parameter name then forms the entire condition. A condition may test `OS` for equality with an operating-system enum value such as `.WINDOWS`, and the block that follows is included only when that comparison holds. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 5:00:29] [@jblow-stream-2022-07-07-bananas-resurrections, 3:21:13] [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 2:17:01] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:16:00] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 5:00:01]

```jai
#if OS == .WINDOWS {
```

## Scope

A static if has no scope of its own. Its block is delimited by braces, but those braces do not open a lexical region, and by default its declarations are moved into the enclosing scope, where they are visible. A symbol referenced inside a static if may be looked up outward as far as module scope. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 4:18:41] [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 2:20:28] [@raphael-luba-2026-06-17-jai-compiler-bug-smashing-party, 0:21:09] [@jblow-stream-2025-03-19-overtime-contingency-protocol, 1:17:24]

## Declarations

A declaration introduced by a static if is marked as inserted by it, and a declaration written in its block may also be marked as exported. A static if may appear between the members of a struct, and the declarations it includes are placed at the lexical position where it is written. A static if may also insert declarations into data scopes, and an overload inserted this way is placed at the same spot in the struct as the declaration it overloads. A static if inside a struct can add a field. [@jblow-2018-06-01-livestream-early-morning-bug-fixes-30, 0:07:49] [@jblow-stream-2019-01-29-morning-bug-fix, 0:10:16] [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag, 1:04:51] [@jblow-2018-05-29-scope-speedup-part-2, 0:47:53] [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag, 1:56:57] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 2:55:49]

```jai
#if OS == .WINDOWS {
    wgl_window: WglWindow;
}
```

## Evaluation

A static if adds no runtime cost. Its condition is evaluated when the macro that contains it is inserted, so an excluded branch contributes no runtime work. A polymorphic procedure has its static if evaluated as the compiler generates each procedure for a given type instantiation. A polymorphic struct has its static if evaluated when the compiler produces the struct. A static if whose condition depends on a Boolean compile-time parameter, such as `$IS_SIN`, is not guaranteed to have its branch eliminated by optimization when the compiler does not know the parameter's value. [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 0:56:17] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 1:35:00] [@jblow-2017-01-22-demo-renamers-static-if, 1:30:12] [@jblow-2017-01-22-demo-renamers-static-if, 1:30:04] [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 0:41:49]

## Errors and restrictions

Code inside a static if must parse, but it need not type-check, and a procedure it references need not exist when the code is excluded. A static if cannot wrap only one line inside a `while` loop. When the condition is false, the compiler discards everything in the block. A compile-time if can therefore remove a block that would otherwise cause a compilation error. A static if is expected to let the compiler remove assembly blocks in code paths that do not apply. [@jblow-stream-2019-01-29-compiler-work-using-improvements, 1:40:48] [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 3:12:48] [@jblow-2017-10-04-compiler-debugging, 0:07:51] [@jblow-stream-2019-01-29-compiler-programming-3, 0:11:09] [@tsoding-daily-2022-12-14-this-language-created-gamedev-it-shows, 0:51:38] [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:51:40]
