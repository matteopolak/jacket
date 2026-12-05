# Foreign procedures and C calls

`#foreign` procedures, `#c_call` and calling conventions.

## Calling conventions

A function declaration sets a calling convention that governs the way calls to it are made. [@jblow-clips-2026-10-17-why-linux-binaries-are-hard-distribute, 0:14:37] [@jblow-stream-2024-11-06-compiler-q-september-2024, 1:52:02] Procedures in Jai may use a custom calling convention. [@x-2020-10-21-1319002963801743360] The compiler's C call interface covers several calling conventions, including those of System V and Windows. [@jblow-stream-2022-08-12-grindy-compiler-backend-cleanup, 1:46:24]

Code produced by the LLVM backend and code produced by the x64 backend follow different calling conventions, so DLL calls cannot be made between them. [@jblow-clips-2026-10-17-why-linux-binaries-are-hard-distribute, 0:15:19] A non-struct value of at most eight bytes is handed to a procedure by value, using registers. [@jblow-stream-2021-12-16-saturday-night-value-delivery-party, 1:13:59] A struct, or any value larger than eight bytes, is passed through a register holding a pointer to it. [@jblow-stream-2021-12-16-saturday-night-value-delivery-party, 1:14:14]

## C call procedures

A Jai procedure can be declared to use the C calling convention, so that languages supporting that convention can call it. [@jblow-stream-2021-08-26-juicing-2, 0:09:11] In error messages, procedure types that use this convention are printed with `#c_call`. [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 2:30:08]

A `#c_call` procedure that is used only as a parameter type of another procedure is accepted without an ABI error. [@jblow-stream-2022-11-01-delivering-value-people, 0:34:52] If an argument is required to be native, passing a procedure that uses the C calling convention is a type mismatch. [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-dz61jrlgsnu, 2:08:05] Non-foreign `#c_call` procedures can be called at compile time when they take or return structs. [@jblow-stream-2021-12-19-delivering-value-people-short-stream, 0:57:19]

### Struct arguments

On Windows, the necessary copy of each struct passed as an argument to a `#c_call` procedure is aligned to 16 bytes. [@jblow-stream-2021-12-19-delivering-value-people-short-stream, 0:57:19] On System V, the compiler creates no extra stack copy of a struct passed to a `#c_call` procedure. [@jblow-stream-2021-12-19-delivering-value-people-short-stream, 0:57:19]

### Context

A C call routine has no hidden context pointer parameter and cannot see the context. [@tsoding-daily-2026-05-27-i-rewrote-my-entire-project-jai, 1:46:16] [@gabriel-miranda-2026-11-02-making-ui-library-from-scratch-using, 0:41:46] Code reached through a C-convention callback has no context and must push one with `push_context` before invoking a procedure that uses a different convention, such as a native procedure. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 0:55:01] [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 4:39:42]

### Arguments

Procedures written in C or in other languages are prevented from modifying struct arguments and other large arguments. [@jblow-stream-2021-03-22-rescuing-sidney-coleman-from-purgatory-3, 4:14:41] [@jblow-stream-2021-03-22-rescuing-sidney-coleman-from-purgatory-3, 4:35:01] In a C procedure, the `vars` parameter can only be the final argument. [@jblow-stream-2021-04-28-compilerino, 0:41:32]

## Calls to C functions

C functions can be reached through a library that handles name mangling for C calls. [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:28:22] Code from a C library can run at compile time to compute the value of a compile-time constant. [@tsoding-daily-2026-04-04-raylib-from-jai, 2:10:07]

## Foreign procedures

### Declaring foreign procedures

A procedure declaration marked `#foreign` names a foreign library after the keyword, as in the declaration below. [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2, 1:47:25]

```jai
glDepthFunc :: (func: GLenum) #foreign gl;
```

The implementation of a `#foreign` procedure can be written in C. [@jblow-2018-02-05-super-stream-sunday-more-compiler-debugging, 1:44:23] Context arguments are accepted by foreign procedures, except where the context has been explicitly left out. [@tsoding-daily-2024-12-10-jai-ready-production, 2:02:51]

### Foreign libraries

`#foreign_library` names a library distributed with the code, whereas `#foreign_system_library` names one installed separately on the system. [@jblow-stream-2019-01-29-compiler-programming-7, 2:06:59] `#foreign_system_library` followed by a quoted library name declares a foreign system library, which is installed separately on the system. [@jblow-stream-2019-01-29-compiler-programming-7, 2:07:25]

On Linux, `#foreign_system_library` searches for a `.so` suffix automatically when the library name uses one. [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-lnwkzb7vbk, 3:21:54] The standard modules pick their foreign system library based on the operating system. [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 2:38:06]

- On Windows, the library is `msvcrt`. [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 2:38:06]
- On Linux, it is `m`. [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 2:38:06]
- On macOS, it is `c`. [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 2:38:06]

### Restrictions and errors

A foreign procedure cannot return more than one value. [@jblow-2018-05-27-serious-lambda-refactor-part-2, 1:14:02] Each of `load`, `run`, and `foreign library` must be used at top level; putting one inside a struct is an error. [@jblow-stream-2019-01-29-compiler-debugging-simplification-3, 1:05:17] When a call to a foreign procedure fails, the compiler reports the call as a foreign procedure call and names the procedure involved. [@jblow-stream-2019-01-29-compiler-programming-better-procedure-calls, 1:53:45] Invoking a foreign procedure during compilation is an error when it is imported through `#foreign_library` and no dynamic library is available. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 2:33:43]
