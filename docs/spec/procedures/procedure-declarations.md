# Procedure declarations and bodies

Declaring procedures: headers, bodies, signatures and notes.

## Declaration syntax

A procedure declaration begins with the procedure name, followed by `::` and a parameter list in parentheses. A return type, when present, is written after `->` following the parameter list. A braced body, when present, follows the signature. The keyword `proc` is not part of this form.[1][2][3][4][5][6]

A signature without a body is not a procedure. In a constant, `name :: (r: int) -> bool;` is an error: write `#type (r: int) -> bool` to name a procedure type, or add a directive such as `#foreign` for a procedure defined elsewhere.[7][8]

```jai
is_left_handed :: (r: Accumulated_Reflections) -> bool #foreign;
Predicate :: #type (r: int) -> bool;
```

A procedure with no parameters is written with an empty parameter list, `()`, followed by its braced body. The example below opens the body of such a procedure.[9][10]

```jai
draw_side_undo_panel :: () {
```

A procedure value can be declared with a single colon rather than `::`, and its signature may contain a pointer parameter. The example below declares a procedure value with one pointer parameter named `self`.[11]

```jai
update_proc : (self : *Invader);
```

## Parameters and return values

A procedure may declare named return values, written as a parenthesized list of names and types after `->`. A single named return value can be written in the same parentheses. The example below declares one named return value, `pressed_flash_factor`, of type `float`.[12][13]

```jai
update_action_durations :: (state: *Button_State, theme: *Button_Theme, begin: bool, dt: float) -> (pressed_flash_factor: float)
```

A parameter may be given a default value, written after its type following `=`. A parameter list may end with a trailing comma after its last item, and the parser accepts it. The example below gives the parameter `handle` a default value of `null`.[14][15][16]

```jai
ui_get_button_state :: (key: Key_Code, handle: *void = null) -> Key_Current_State
```

## Constant procedures

A procedure declared as a constant with the `::` shorthand has its type inferred from its value, so the type is not written. The shorthand is equivalent to the explicit long form. A constant procedure declaration is substituted early in compilation, so a call that names it is rewritten to name the procedure it refers to.[17][18][19]

## Names and notes

All procedures are lambdas, and a declaration that binds a name to a lambda makes that procedure named. A procedure is anonymous when no name is bound to it, and non-anonymous when one is.[20][21]

A procedure declaration note can sit only on a declaration, and other statements and expressions cannot carry one. Notes on the declaration apply to the procedure, although they are technically stored on the declaration.[22][23]

## Procedure headers

The compiler processes each procedure in two parts, its header and its body. Headers pass through the pipeline before bodies, so a header can be made available before its body, which may arrive later. Once a header is ready, enough type information exists for other code to check calls to that procedure. Waiting for every body before compiling can prevent mutually recursive procedures from compiling.[24][25][26][27][28][29]

## Procedure bodies

A procedure owns its whole body, and the declarations inside the body are resolved in order after the header is available. An earlier call can be resolved while a later declaration in the body has not yet had its type inferred. Within a procedure scope, a call may refer to a later declaration when that declaration is constant.[30][31][32]

A procedure body is type checked only when it is live. The compiler reaches a header when it is needed, for example for overload resolution, but it does not always compile the body, which waits until the procedure is called.[33][34]

Statements inside a procedure body are not treated as separate compilation units, and individual declarations inside a body are not queued separately.[35][36]

A procedure body can dereference pointers automatically. Resubmitting a body can change the types of expressions inside it, but the procedure's signature remains the same.[37][38]

## Header restrictions

A procedure declared inside a struct may name the struct with `#this` in its header. A header that makes the struct's own type depend on that procedure's type would be circular, so keep such dependencies in the body. A header must not produce a struct instantiation that depends on the struct's size, and that size dependency should be produced by the body. The compiler determines whether a procedure is polymorphic while parsing, but a procedure with struct arguments can be unrecognized as polymorphic at that stage.[39][40][41]

[1]: @andreherman-2026-11-18-pong-from-scratch-jai-1 0:03:54
[2]: @cakez-2023-11-27-i-tried-jai-can-it-replace 0:09:08
[3]: @jblow-stream-2024-10-05-vrholio 0:27:41
[4]: @jblow-stream-2025-03-29-buying-melania-coin 1:15:31
[5]: @reddit-2026-10-03-im-building-gui-framework-jai-writing-pdojmrr
[6]: @karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live 0:04:24
[7]: @jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza 1:59:29
[8]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0 2:31:54
[9]: @jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long 0:18:13
[10]: @jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long 2:30:26
[11]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0 0:50:04
[12]: @jblow-stream-2025-09-29-kick-out-jams 0:15:32
[13]: @jblow-stream-chaos-can-we-kill-him 1:42:45
[14]: @jblow-stream-2023-06-29-try-editor-shnfl0cvy4c 0:05:09
[15]: @jblow-stream-2026-03-13-compiler 1:11:51
[16]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him 2:06:13
[17]: @nuno-afonso-2020-01-10-joy-programming-jai-part-5-functions 0:07:05
[18]: @nuno-afonso-2020-01-10-joy-programming-jai-part-5-functions 0:06:33
[19]: @jblow-2017-06-26-compiler-programming-prep-polymorphism-cleanup 1:03:13
[20]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8 2:17:18
[21]: @jblow-stream-2019-01-29-compiler-debugging-simplification-8 0:21:48
[22]: @jblow-2020-12-06-q-programming-language-users 1:36:42
[23]: @jblow-stream-2019-01-29-compiler-demo-small-features-improvements 1:51:55
[24]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8 0:23:50
[25]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8 0:23:25
[26]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 2:08:17
[27]: @jblow-stream-2021-09-16-value 0:35:16
[28]: @jblow-stream-2021-09-16-value 1:50:13
[29]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8 0:23:41
[30]: @jblow-2015-04-09-rewriting-dependency-system 0:16:06
[31]: @jblow-stream-2019-01-29-compiler-debugging-programming-programming 0:50:59
[32]: @jblow-stream-2019-11-06-chillaxed-compiler-working-stream 1:16:04
[33]: @jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved 1:29:06
[34]: @jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove 1:42:13
[35]: @jblow-stream-2020-06-22-programming-discussion-making-programming 2:32:40
[36]: @jblow-2017-10-06-compiler-debugging-4 0:44:50
[37]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 0:03:43
[38]: @jblow-stream-2019-01-29-gameplay-code-help-fill-out-games 0:46:12
[39]: @jblow-stream-2022-03-15-delivering-value-people 1:09:36
[40]: @jblow-stream-2019-09-04-working-that-compiler-stuff-3 4:56:12
[41]: @jblow-stream-2019-09-04-compiler-cleanup-patrol 0:24:49
