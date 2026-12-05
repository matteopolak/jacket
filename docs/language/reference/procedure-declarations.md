# Procedure declarations and bodies

Declaring procedures: headers, bodies, signatures and notes.

## Declaration syntax

A procedure declaration has the form of a name, `::`, a parenthesized parameter list and a body in braces. [@jblow-stream-2024-10-05-vrholio, 0:27:41]

A procedure declaration does not use the `proc` keyword. [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 0:04:24]

Procedure definitions are subject to the same declaration rules as variables and constants. [@valigo-2026-05-19-world-not-ready-jai, 0:03:55]

A return type, when present, follows the parameter list after `->`. [@jblow-stream-2026-06-25-delivering-value-people, 1:16:15]

```jai
detect_conflicts :: (manager: *Entity_Manager, t: *Move_Transaction) -> Conflict {
```

A procedure with no parameters writes an empty parameter list, `()`, before its body. [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 0:18:13]

```jai
draw_side_undo_panel :: () {
```

## Parameters

Each parameter is written as a name, a colon and a type. [@jblow-stream-2021-08-17-chaos-can-we-kill-him, 1:42:45]

A parameter may give a default value after its type, introduced by `=`. [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him, 2:06:13] [@jblow-stream-2023-06-29-try-editor-shnfl0cvy4c, 0:05:09]

```jai
command_ls :: (arg: string = {})
```

A procedure header may end with a trailing comma after its last item. [@jblow-stream-2026-03-13-compiler, 1:11:51]

## Return values

Named return values are written as a parenthesized list after `->`, with a name and a type for each value. [@jblow-stream-2021-08-17-chaos-can-we-kill-him, 1:42:45]

```jai
update_action_durations :: (state: *Button_State, theme: *Button_Theme, begin: bool, dt: float) -> (pressed_flash_factor: float)
```

## Procedures and lambdas

Every procedure is a lambda, and a regular function declaration attaches a name to one. [@jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8, 2:17:18]

A procedure with a name bound to it is non-anonymous, and one without a name is anonymous. [@jblow-stream-2019-01-29-compiler-debugging-simplification-8, 0:21:48]

A declaration flagged as a procedure body has no name binding of its own and is attached to a lambda. [@jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8, 0:35:25]

A body has no link to the namespace declaration that names its procedure. [@jblow-stream-2019-01-29-big-compiler-refactor, 3:57:35]

Constant procedure declarations get substituted for their names early in compilation. [@jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup, 1:03:13]

## Procedure headers

A procedure is handled as two separate pieces, a header and a body. [@jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8, 0:23:25]

The header passes through the compiler pipeline before the body does. [@jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8, 0:23:50]

Each body is linked to the header of its own procedure. [@jblow-stream-2021-09-16-value, 0:36:50]

The compiler exposes a procedure's header at every point where a caller of that procedure is encountered. [@jblow-stream-2021-09-16-value, 0:36:03]

Once a header is complete, its type information is enough for call sites to be checked. [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 2:08:17]

Callers do not have to wait for a body to finish compiling, because the header is resolved first. [@jblow-2017-02-04-livestream-compiler-debugging, 0:36:16]

If compilation must wait for every body, mutually recursive procedures can stop the program from compiling. [@jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8, 0:23:41]

Once the header is parsed, the compiler can tell whether the procedure is polymorphic, but a procedure with struct arguments may not yet be recognized as polymorphic at that point. [@jblow-2017-06-26-compiler-programming-polymorphism-cleanup-1, 0:01:30] [@jblow-stream-2019-09-04-compiler-cleanup-patrol, 0:24:49]

A header cannot instantiate structs in a size-dependent manner, and the body generates that size dependency instead. [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 4:56:12]

## Procedure bodies

Type checking of a procedure body happens only once the body becomes live. [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 1:29:06]

Compilation of a procedure can stop partway, once the types of its opening section have been inferred, and resume later. [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 5:01:07]

The compiler waits until certain basic types have a determined size before it compiles procedures. [@jblow-stream-2020-07-23-compiler-working-stuff, 3:43:43]

Every procedure in a module is compiled, including procedures that no code calls. [@jblow-stream-2020-07-23-programming-compiler-module-code-documenting, 3:00:50]

A statement in a body is not a compilation unit of its own. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:32:40]

Declarations in a body are handled in the order they appear, so an earlier call can be resolved before a later declaration has its type. [@jblow-stream-2019-01-29-compiler-debugging-programming-programming, 0:50:59]

Within a procedure scope, a call can name a procedure declared below it, provided that declaration is constant. [@jblow-stream-2019-11-06-chillaxed-compiler-working-stream, 1:16:04]

When a body is resubmitted, it appears again, the types of expressions inside it may change, and the procedure prototype stays the same. [@jblow-stream-2021-09-16-value, 0:39:50] [@jblow-stream-2019-01-29-gameplay-code-help-fill-out-games, 0:46:12]

A constructor directive may hold a procedure body inline, in place of a reference to an external procedure. [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:46:08]

## Notes

Only declarations carry notes; other statements and expressions do not. [@jblow-2020-12-06-q-programming-language-users, 1:36:42]

A note placed on a declaration applies to the procedure it declares, although it is stored on the declaration. [@jblow-2018-06-06-q-after-compiler-demo-small-features, 0:39:13]

## Errors

A reference to `this` in a procedure header is an error, because it creates a circular dependency between the header's type and the type of `this`. [@jblow-stream-2022-03-15-delivering-value-people, 1:09:36]

The compiler can report that it cannot finish compiling a procedure or generating code for it, and a loop among compile-time calls or `run` is one possible cause. [@jblow-stream-2019-01-29-cbi-compiler-bug-investigation, 0:24:30]
