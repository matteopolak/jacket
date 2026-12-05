# Static if

Compile-time `#if`.

## Form

A static if, written with `#if`, is a conditional that is resolved at compile time. [@jblow-stream-2021-03-21-compiler-programming, 1:38:47] [@nuno-afonso-2020-01-29-joy-programming-jai-part-9-macros, 0:16:02]
A static if forms a statement. [@jblow-stream-2019-01-29-compiler-programming-6, 1:09:36]
The condition may be a compile-time parameter such as `IS_SIN`, and the enclosed code is included or excluded accordingly. [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 2:17:01] [@jblow-2017-01-22-demo-renamers-static-if, 1:22:50]

## Operating system conditions

A condition may compare `OS` to an enum value such as `.WINDOWS` using `==`. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:16:00]
Two such comparisons may be joined with `||`, as in the following line. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 5:00:29]

```
#if OS == .MACOS || OS == .IOS
```

## Scope

A static if block does not create a scope. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 4:18:41]
By default, a static if inserts its members into the enclosing scope, where they are visible. [@raphael-luba-2026-06-17-jai-compiler-bug-smashing-party, 0:21:09] [@raphael-luba-2026-05-14-jai-compiler-bug-smashing-party, 0:21:09] [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 2:20:28]
Symbols referenced inside a static if can be resolved through to module scope, which is permitted. [@jblow-stream-2025-03-19-overtime-contingency-protocol, 1:17:24]
A declaration that a static if brings in is flagged as inserted by it. [@jblow-2018-06-01-livestream-early-morning-bug-fixes-30, 0:07:49]
Such a declaration may also be exported. [@jblow-stream-2019-01-29-morning-bug-fix, 0:10:16]

## Struct members

A static if may appear between the members of a struct and include declarations at that point. [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag, 1:04:51]
Such declarations sit in the struct where the static if is written. [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag, 1:05:00]
An overload inserted this way takes the same place in the struct. [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag, 1:56:57]
The next example includes a field only on Windows. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 2:55:49]

```
#if OS == .WINDOWS {
    wgl_window: WglWindow;
}
```

## Evaluation

Using a static if incurs no runtime cost. [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 0:56:17]
Inside a macro, the condition is resolved when the macro is inserted, so an excluded branch has no effect at run time. [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 1:35:00]
In a polymorphic procedure, the condition is evaluated when the compiler generates the procedure for a type instantiation. [@jblow-2017-01-22-demo-renamers-static-if, 1:30:12]
In a polymorphic struct, the condition is evaluated when the compiler constructs the struct. [@jblow-2017-01-22-demo-renamers-static-if, 1:30:04]
The compiler is expected to delete assembly blocks on paths the condition rules out. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:51:40]

## Parsing and discarded code

Code inside a static if needs to parse, whereas type-checking it is optional. [@jblow-stream-2019-01-29-compiler-work-using-improvements, 1:40:48]
A procedure named in an excluded static if need not exist. [@jblow-stream-2019-01-29-compiler-work-using-improvements, 1:40:55]
When a condition rejects a scope, its items are discarded, but only after they have gone through the compilation stages. [@jblow-stream-2019-01-29-compiler-programming-3, 0:11:09]
A static if can drop a whole block whose inclusion would produce a compile error. [@tsoding-daily-2022-12-14-this-language-created-gamedev-it-shows, 0:51:38]

## Loops

A static if may not enclose a single line inside a while loop. [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-lnwkzb7vbk, 3:12:48]
Inside a loop, a static conditional can emit its condition as runtime code. [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-lnwkzb7vbk, 3:12:55]
