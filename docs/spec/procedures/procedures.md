# Procedures

Procedure declarations, types, calls, inlining and notes.

## Terminology

Jai uses the word procedure for what most other languages call a function. A procedure is a value, every procedure is a lambda, and a declaration binds a name to it. In this usage, a function is a procedure with no side effects.[1][2][3][4][5]

## Declaration

A procedure is declared by writing `::` after its name, and the name then denotes a constant. A procedure type may list parameter types without names. A parameter in a declaration needs a type or a default value. Forward references to procedures are allowed within an imperative scope, and a procedure cannot be declared inside an enum.[6][7][8][9][10]

## Procedures in structs

A procedure written inside a struct uses the struct as its namespace. It is an ordinary procedure, not a member function, and Jai structs have no member functions. Its body cannot use the struct's members without an instance, such as one passed as a parameter.[11][12][13]

## Parameters

Each procedure accepts compile-time or runtime arguments. By default, each procedure is given a context parameter.[14][15]

A parameter can take `#caller_location` as its default value, so that an omitted argument supplies the location of the caller. The value is the place in the source where the caller's code lies. The example below shows a parameter whose default is `#caller_location`.[16][17]

```jai
loc := #caller_location
```

## Procedure values

A procedure may be passed as an argument to another procedure or assigned to a variable, and an array can contain procedures. Any expression that yields a procedure of the matching type is accepted where a procedure is required.[18][19][20][21]

## Call resolution

The `#procedure_of_call` directive gives the procedure that a call expression would invoke, without calling it. This choice is made at compile time.[22][23]

## Calling convention

`#c_call` gives a procedure the C calling convention. The example below shows such a declaration, with `s32`, `WPARAM` and `LPARAM` parameters and an `s64` result.[24]

```jai
low_level_keyboard_proc :: (n_code: s32, wparam: WPARAM, lparam: LPARAM) -> s64 #c_call {
    // ...
}
```

## Runtime presence

A constant procedure takes no room in instances of the struct that declares it. Taking a procedure's address counts as a use of the procedure. Referring to a value on the stack of another procedure is an error.[25][26][27]

## Notes and type information

Compile-time code can read the notes attached to procedures. With `#type_info_procedures_are_void_pointers`, a procedure in `Type_Info` is stored as a `void` pointer when its concrete type is unnecessary. Procedure names and locations remain available, and the amount of `Type_Info` data is smaller.[28][29]

[1]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:26:22
[2]: @jblow-2017-01-25-livestream-compiler-refactoring-cleanup 0:17:37
[3]: @jblow-2017-07-28-checking-print-calls 2:10:01
[4]: @unofficial-abner-coimbre-2019-01-11-1-jai-wednesday-language-basics 0:03:56
[5]: @jblow-2015-10-15-demo-self-browsing-code-compiler-message 0:54:16
[6]: @cakez-2023-11-27-i-tried-jai-can-it-replace 0:09:12
[7]: @jblow-stream-2023-07-21-quality-craftsmanship 1:42:06
[8]: @jblow-stream-2019-09-04-compiler-cleanup-patrol 0:38:25
[9]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 4:13:41
[10]: @jblow-stream-2023-02-20-golden-monkeyfest-22 3:14:08
[11]: @episode-7-unions-2026-11-24-learning-jai-programming 0:22:57
[12]: @jblow-stream-2019-09-04-learning-adts-clojure-transpiled-wasm-aws 1:46:47
[13]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 2:12:54
[14]: @jblow-stream-2021-06-07-editing-text-files-2 0:51:51
[15]: @context-free-2022-08-01-context-dynamic-scope-lisp-jai-odin 0:10:13
[16]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him 2:55:06
[17]: @valigo-2026-05-19-world-not-ready-jai 0:25:06
[18]: @valigo-2026-05-19-world-not-ready-jai 0:05:52
[19]: @jblow-stream-2021-12-10-documenting-continued 1:59:32
[20]: @jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice 1:52:18
[21]: @jblow-2017-01-22-demo-renamers-static-if 0:51:16
[22]: @jblow-stream-2021-11-30-documentapalooza-day-2 2:00:10
[23]: @jblow-stream-2019-01-29-libraries-discussion 1:24:18
[24]: @valigo-2025-01-18-jai-game-tools-programming-windows-edition 0:26:25
[25]: @jblow-stream-2019-01-29-demo-implicit-polymorphism-stronger-type-info 0:42:43
[26]: @tsoding-daily-2022-02-11-automatically-removing-unused-code 0:42:43
[27]: @jblow-stream-2021-11-14-pre-dinner-compiler-fixing 0:20:12
[28]: @jblow-stream-2021-07-21-discussion-about-notes 0:29:54
[29]: @jblow-stream-chaos-can-we-kill-him 1:42:23
