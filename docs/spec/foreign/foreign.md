# Foreign procedures and C calls

`#foreign` procedures, `#c_call` and calling conventions.

## Foreign libraries

### Library directives

The `#library` directive names a library shipped with the code, while `#system_library` names a library installed separately on the system. A system library is declared by writing `#system_library` followed by the library name in quotes.[1][2][3]

```jai
dsound :: #system_library "dsound";
```

`#foreign_library` and `#foreign_system_library` are older spellings of the same directives. They still compile, with a warning.[1]

A library directive takes flags after commas, as in `#library,system,link_always "name"`: `system`, `no_dll`, `no_static_library` and `link_always`. Any other flag is an error.

A library directive cannot appear inside a struct.[4]

## Foreign procedures

### Declaring foreign procedures

A procedure declaration can end with `#foreign` followed by a foreign library name, and such a procedure is foreign. A procedure declared with `#foreign` can be implemented in C. A procedure can name a library declared with `#system_library` as its foreign library. When a call to a foreign procedure fails, the compiler identifies the call as a foreign procedure call and reports the procedure involved.[5][6][7][8] A foreign procedure cannot be polymorphic: the library has one procedure of the name, with one signature.

## C calls

### Calling convention

A function declaration sets the calling convention, and that convention determines how the function is called. A Jai procedure can be declared callable with the C calling convention so that languages supporting it can call it. In error messages that print a procedure type, the compiler shows `#c_call` for such a procedure. The `#c_call` notation follows the return type in a procedure declaration.[9][10][11][12][13]

```jai fragment
mapping_setting_hook_proc :: (n_code: s32, wparam: WPARAM, lparam: LPARAM) -> s64 #c_call {
    // ...
}
```

### Passing and returning values

Between Jai procedures, a non-struct value of eight bytes or less is passed by value in registers, and a struct or a larger value is passed as a pointer to it. A `#c_call` procedure passes arguments as the platform's C ABI does. On Windows, the compiler aligns the copy it makes of a struct argument to a `#c_call` function to 16 bytes. On System V, the compiler does not create an extra stack copy of such a struct argument. The C calling convention supports only one return value, so a foreign procedure cannot return multiple values. A `#c_call` procedure and a `#c_call` procedure type cannot either.[14][15][16][17]

### Procedure arguments

C varargs can only be the last argument of a foreign procedure. When a procedure argument must be native, supplying a procedure that uses the C calling convention is a type mismatch.[18][19]

### Context

A `#c_call` procedure does not accept the hidden context pointer that Jai procedures require, and neither does a foreign procedure. A callback entered through the C calling convention has no context, so a context must be pushed before calling a function that does not use that convention. A `#c_call` procedure cannot call a native procedure without using `push_context`.[20][21][22][23]

## Compile-time calls

The compiler supports compile-time calls to `#c_call` functions that are not `#foreign` and take or return structs. The compiler reports an error for a compile-time call to a foreign procedure imported through `#library` when no dynamic library is provided.[24][25][16]

[1]: @jblow-stream-2019-01-29-compiler-programming-7 2:06:59
[2]: @jblow-stream-2019-01-29-compiler-programming-7 2:07:25
[3]: @4iwen/jai-glfw
[4]: @jblow-stream-2019-01-29-compiler-debugging-simplification-3 1:05:17
[5]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2 1:47:25
[6]: @jblow-2018-02-05-super-stream-sunday-more-compiler-debugging 1:44:23
[7]: @jblow-stream-2022-07-31-value-go-brrrrrrr 0:44:32
[8]: @jblow-stream-2019-01-29-compiler-programming-better-procedure-calls 1:53:45
[9]: @jblow-clips-2026-10-17-why-linux-binaries-are-hard-distribute 0:14:37
[10]: @x-2020-10-21-1319002963801743360
[11]: @jblow-stream-2021-08-26-juicing-2 0:09:11
[12]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og 2:30:08
[13]: @valigo-2025-01-18-jai-game-tools-programming-windows-edition 5:30:16
[14]: @jblow-stream-2021-12-16-saturday-night-value-delivery-party 1:13:59
[15]: @jblow-stream-2021-12-16-saturday-night-value-delivery-party 1:14:14
[16]: @jblow-stream-2021-12-19-delivering-value-people-short-stream 0:57:19
[17]: @jblow-2018-05-27-serious-lambda-refactor-part-2 1:14:02
[18]: @jblow-stream-2021-04-28-compilerino 0:41:32
[19]: @jblow-stream-2021-07-29-harvey-dent-can-we-trust-him 2:08:05
[20]: @tsoding-daily-2026-05-27-i-rewrote-my-entire-project-jai 1:46:16
[21]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 0:31:41
[22]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec 0:55:01
[23]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 4:39:42
[24]: @tsoding-daily-2026-04-04-raylib-from-jai 2:10:07
[25]: @jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one 2:33:43
