# Procedure declarations and bodies

A procedure declaration is a name, `::`, a signature and a body.

## Declaration syntax

A procedure declaration begins with the procedure name, followed by `::` and a parameter list in parentheses. A return type, when present, is written after `->` following the parameter list, and a braced body, when present, follows the signature. The keyword `proc` is not part of this form.[1][2][3][4][5][6]

A signature without a body is not a procedure. In a constant, `name :: (r: int) -> bool;` is an error: write `#type (r: int) -> bool` to name a procedure type, or add a directive such as `#foreign` for a procedure defined elsewhere.[7][8]

```jai
is_left_handed :: (r: Accumulated_Reflections) -> bool #foreign;
Predicate :: #type (r: int) -> bool;
```

A procedure with no parameters is written with an empty parameter list, `()`, followed by its braced body.[9][10]

```jai
draw_side_undo_panel :: () {
```

A variable of procedure type is declared with a single colon, and its type may contain a pointer parameter, such as one named `self`.[11]

```jai
update_proc : (self : *Invader);
```

## Parameters and return values

A procedure may declare named return values, written as a parenthesized list of names and types after `->`, and a single named return value can be written in the same parentheses.[12][13]

```jai
update_action_durations :: (state: *Button_State, theme: *Button_Theme, begin: bool, dt: float) -> (pressed_flash_factor: float)
```

A parameter may be given a default value, written after its type following `=`, and a parameter list may end with a trailing comma after its last item.[14][15][16]

```jai
ui_get_button_state :: (key: Key_Code, handle: *void = null) -> Key_Current_State
```

## Constant procedures

A procedure declared as a constant with the `::` shorthand has its type inferred from its value, so the type is not written, and the shorthand is equivalent to the explicit long form. A constant procedure declaration is substituted early in compilation, so a call that names it is rewritten to name the procedure it refers to.[17][18][19]

## Names and notes

All procedures are lambdas, and a declaration that binds a name to a lambda makes that procedure named. A procedure is anonymous when no name is bound to it.[20][21]

A procedure declaration note can sit only on a declaration, and other statements and expressions cannot carry one. Notes on the declaration apply to the procedure, although they are technically stored on the declaration.[22][23] Compile-time code can read them.[24][25]

## Deprecation

`#deprecated`, written after the signature and before the body, marks a procedure as deprecated, and a string after the directive can say what to use instead. The procedure can still be called, and each call gives a warning with that text.[26]

```jai
old_area :: (w: float, h: float) -> float #deprecated "use area" {
    return w * h;
}
```

## Type information

With `#type_info_procedures_are_void_pointers`, a procedure in `Type_Info` is stored as a `void` pointer when its concrete type is unnecessary. Procedure names and locations remain available, and the amount of `Type_Info` data is smaller.[24][25]

## Headers and bodies

Each procedure has two parts, its header and its body, and headers are dealt with first, so a header can be made available before its body, which may arrive later. Once a header is ready, enough type information exists for other code to check calls to that procedure. Waiting for every body before compiling can prevent mutually recursive procedures from compiling.[27][28][29][30][31][32]

## Procedure bodies

A procedure owns its whole body, and the declarations inside the body are resolved in order after the header is available. An earlier call can be resolved while a later declaration in the body has not yet had its type inferred, and within a procedure scope a call may refer to a later declaration when that declaration is constant.[33][34][35]

The compiler type checks the body of every procedure of the program that is not polymorphic, whether or not anything calls it. The body of a module's procedure is checked when the program uses it.

A procedure body can dereference pointers automatically when it accesses members.[36]

## Header restrictions

A procedure declared inside a struct may name the struct with `#this` in its header. A header that makes the struct's own type depend on that procedure's type would be circular, so keep such dependencies in the body. A header must not produce a struct instantiation that depends on the struct's size; that dependency belongs in the body.[37][38]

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
[24]: @jblow-stream-2021-07-21-discussion-about-notes 0:29:54
[25]: @jblow-stream-chaos-can-we-kill-him 1:42:23
[26]: @jblow-2018-02-13-demo-arguments-after-varargs-array-bool 0:01:23
[27]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8 0:23:50
[28]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8 0:23:25
[29]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 2:08:17
[30]: @jblow-stream-2021-09-16-value 0:35:16
[31]: @jblow-stream-2021-09-16-value 1:50:13
[32]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8 0:23:41
[33]: @jblow-2015-04-09-rewriting-dependency-system 0:16:06
[34]: @jblow-stream-2019-01-29-compiler-debugging-programming-programming 0:50:59
[35]: @jblow-stream-2019-11-06-chillaxed-compiler-working-stream 1:16:04
[36]: @valigo-2025-02-02-jai-metaprogramming-detecting-implicit 0:03:43
[37]: @jblow-stream-2022-03-15-delivering-value-people 1:09:36
[38]: @jblow-stream-2019-09-04-working-that-compiler-stuff-3 4:56:12
