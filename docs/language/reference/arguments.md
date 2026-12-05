# Parameters and arguments

Parameters, default and named arguments, varargs and how arguments are passed.

## Parameter declarations

### Form

Each call supplies arguments for the parameters of the procedure it calls. [@jblow-stream-2021-11-12-compiler-fixprovements, 0:22:40]

A parameter is declared as a name, a colon, and a type, as the header below shows. [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 0:19:22]

```jai
draw_hud :: (vp: *Viewpoint, dt: float) {
```

Argument lists accept declarations separated by commas. [@jblow-stream-2019-01-29-compiler-livestream-fixing-bugs-small-tasks, 0:42:30]

A semicolon cannot appear in a parameter declaration. [@jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe, 0:49:48]

A pointer parameter is written with `*` before its type. [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0, 0:28:37]

A procedure declaration owns an arguments block, and baking relocates its entries into a constants block. [@jblow-stream-2019-01-29-compiler-debugging-plus-coolio-eye-tracker, 0:35:31]

Parameter variables are placed in the procedure's scope when the procedure is compiled. [@tsoding-daily-2021-07-08-adding-function-arguments-my-language, 1:15:32]

A procedure can declare several out parameters, and `out_params.count` reports how many there are. [@judah-2024-07-03-random-compile-time-bindings-generator-jai, 0:51:21]

## Compile-time parameters

A `$` placed before a procedure parameter's name makes that parameter compile-time. [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 2:17:01]

```jai
sin_or_cos :: (x: float64, $IS_SIN: bool) > float64
```

Putting `$` before a parameter's type makes that parameter polymorphic, as the next example shows. [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 7:10:02]

```jai
count: $32
```

A compile-time argument removes polymorphism from the function, and each function produced fixes that argument to `false` or `true`. [@jblow-stream-2020-06-22-game-programming-animation-related-stuff-7, 1:19:17]

A Boolean parameter known during compilation lets the compiler leave out parts of a function. [@jblow-2018-02-05-super-stream-sunday-more-compiler-debugging, 0:54:13]

The compiler can tell if an argument is constant. [@jblow-stream-2021-11-01-compilers-can-compile-programs, 0:15:01]

Arguments to a procedure invoked through `run` may be values fixed during compilation. [@jblow-stream-2019-01-29-animation-enhancements-variables-turning-change, 1:53:40]

### Type parameters

Types are first-class, and a procedure may be called with a type in argument position, such as `vector 3`. [@valigo-2026-01-27-worst-thing-about-writing-c, 0:18:42] [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1, 2:06:06]

A parameter of type `Type` receives a type value that has to be fixed during compilation, creating a value from that parameter requires its type to be fixed too, and the procedure body may declare local variables of that type. [@jblow-stream-2020-06-22-compiler-lets-documenting, 2:43:00] [@jblow-stream-2021-07-21-discussion-about-notes, 0:51:44]

A type parameter fixed during compilation may be folded into a constant, and the return type then ignores it. [@jblow-stream-2019-01-29-new-years-streamve-compiler-programming, 2:23:56]

### Enum parameters

Given a parameter of an enum type, a dot-prefixed name like `.A` is resolved against that enum. [@reddit-2025-05-16-why-dont-jai-users-share-their-msn1uew]

```jai
Foo :: enum
{
A;
B;
}

bar :: (foo : Foo) {}
bar(.A);
```

## Struct parameters

### Declaration

A struct declaration may list one or several parameters, some of which carry default values. [@episode-7-unions-2026-11-24-learning-jai-programming, 0:18:42]

A struct's parameter list has the same shape as a procedure's parameter list. [@jblow-clips-2026-10-19-why-cs-typedef-makes-parsing-harder, 0:05:42]

A parameter list on a struct declares parameters for that struct only, and the struct is not a procedure as a result. [@jblow-stream-2021-03-21-morning-compiler-programming, 4:20:16]

### Evaluation

Struct parameters are fixed during compilation and cannot change at run time. [@jblow-stream-2021-12-10-documenting-continued, 0:38:01] [@jblow-2016-03-17-demo-structs-parameters, 0:03:26]

A struct parameter can be marked so that its value is required at compile time. [@jblow-clips-2026-10-19-why-cs-typedef-makes-parsing-harder, 0:05:58]

The length of an array in a struct can be determined by one of the struct's parameters, and an array length set by a struct parameter requires that parameter's value during compilation. [@jblow-2016-03-17-demo-structs-parameters, 0:03:19] [@jblow-2020-03-30-discussion-making-programming-language-parsers, 0:30:12]

An expression in a struct's argument block can serve as an argument's default without being bound to it. [@jblow-stream-2022-01-23-chadly-sector, 1:44:37]

Struct arguments take no `$` prefix, because the compiler evaluates them during compilation. [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-xoeznrlzgag, 3:54:20]

For a struct, the argument block and the constant block coincide, since every struct argument is constant. [@jblow-stream-2019-01-29-compiler-debugging-plus-coolio-eye-tracker, 0:35:56]

## Argument passing

An argument no larger than eight bytes is passed by value, and larger arguments may be handed over by reference, yet in the language they are not pointers. [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:03:12]

Struct arguments are passed by value unless the caller intends to modify them. [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:05:05]

A struct passed by value may be stored behind a pointer internally, and the procedure cannot modify it. [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:06:30]

In C terms, a large struct parameter acts as a const reference. [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:04:09]

Jai has no immutable parameters. [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2, 3:09:01]

A parameter that will not be modified may be supplied without using a pointer. [@andreherman-2026-11-26-pong-from-scratch-jai-2-final, 1:12:50]

A procedure argument can be a pointer to a struct, and type checking does not require that struct's size to be known. [@jblow-stream-2019-09-04-working-that-compiler-stuff-2, 0:31:41]

A struct value supplied as a procedure argument can be inferred by Jai. [@reddit-2025-05-16-why-dont-jai-users-share-their-msn1uew]

A procedure may be passed as an argument to another procedure, as the example below shows. [@reddit-2023-07-11-doeswill-jai-have-interfacetrait-types-doeswill-jrjtn90]

```jai
A :: (proc : (int) -> int) -> int {
    return proc(5);
}

B :: (arg : int) -> int { 
    return arg + 1;
}

A(B);
```

A function-pointer parameter can refer to a procedure whose argument is a pointer. [@the-audio-programmer-2023-03-01-chowdsp-coding-livestream-5-plugin-development, 0:30:24]

In a polymorphic call, the compiler does not convert automatically between integer and float arguments. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:06:30]

## Arrays and variable arguments

A Jai procedure can take an array as an argument. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 1:44:51]

A fixed-size array passed as a parameter cannot be modified inside the procedure. [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:02:03]

Arguments of a type-safe variable-argument procedure are packed into `any` structs that the procedure can query. [@jblow-2015-05-06-replacing-printf, 0:03:50]

A statically sized 64-byte array passed to a variable-argument routine is coerced to an array of unknown size, and a count is passed instead of copying all 64 bytes. [@jblow-2017-10-05-compiler-debugging-3, 0:00:38]

## Named and omitted arguments

A struct argument may be supplied by name. [@jblow-2017-06-27-polymorphism-cleanup-5, 0:15:58]

When a call names its arguments, the compiler reorders them. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 1:33:15]

Both `PID` and `Transaction_Id` are aliases of `U32`, so either argument order is accepted. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 2:18:40]

## Context parameters

The runtime context is passed to every procedure as its leading implicit argument, and it supplies allocating and logging procedures. [@jblow-2024-09-16-compiler-q-september-2024, 0:08:00] [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 2:19:38]

After a call's arguments, a double comma can introduce changes to the global context that apply to that call. [@tsoding-daily-2026-06-11-stealing-ideas-from-nixos, 1:22:16]

When a call replaces the allocator with a pool allocator, the procedure runs in that context, and its allocations use the pool allocator. [@tsoding-daily-2026-06-11-stealing-ideas-from-nixos, 1:22:30]

## Module parameters

The `#module_parameters` directive can declare an enum-typed parameter with a default value. [@jblow-stream-2025-03-19-overtime-contingency-protocol, 1:16:50]

```jai
#module_parameters(CHECKING : enum ( NONE; RUN_TIME; COMPILE_TIME; ) = .COMPILE_TIME
```

A default may also be written with `:=`, as the boolean parameter `CHECK_BINDINGS` shows. [@jblow-stream-2022-07-18-line-must-be-drawn-here, 0:34:01]

```jai
#module_parameters (CHECK_BINDINGS := true);
```

The directive takes a first parameter list and an optional second one, as the example below shows. [@jblow-stream-2021-07-02-making-thing, 0:28:04]

```jai
#module_parameters () (MEMORY_DEBUGGER := false, ENABLE_ASSERT := true);
```

Module parameters are evaluated during compilation, so a module can tailor its code to their values. [@jblow-stream-2019-01-29-libraries-discussion, 1:48:32]

Module parameter values may be structs, enums, integers, or types. [@jblow-stream-2019-01-29-libraries-discussion, 1:48:42]

Values of module parameters are kept in a struct that is linked to import data. [@jblow-stream-2023-10-22-delivering-value-people, 0:15:08]

Declarations of module parameters sit in an outer scope of their own, independent of the module's other variables. [@jblow-stream-2023-11-01-nightpiler, 1:25:19]

A module can define the types its parameters use, and those types are available before the rest of the module is compiled. [@jblow-stream-2023-11-01-nightpiler, 1:24:47]

The body of a parameterized module is not compiled until values for its parameters have been supplied. [@jblow-stream-2019-01-29-libraries-discussion, 1:26:13]

A `#import` directive deduplicates imports whose argument lists are identical, and keeps imports with differing argument lists separate. [@jblow-stream-2021-07-02-making-thing, 0:26:08]

Importing a module that has parameters is supported. [@jblow-stream-2021-07-02-making-thing, 2:47:21]

## Program parameters

The second parameter list names program parameters, which the main program sets once and all submodules use. [@jblow-stream-2021-07-02-making-thing, 0:29:16]

When a submodule imports another module, it implicitly uses the program parameter values. [@jblow-stream-2021-07-02-making-thing, 1:00:26]

A module may read a program parameter set by the main program, and importers need neither know about nor re-export it. [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him, 0:47:51]

## Errors

Referring to `this` in a struct argument list is an error, because it forms a circular dependency. [@jblow-stream-2022-03-15-delivering-value-people, 1:12:54]

Omitting a required argument, such as `dt`, or passing one argument where two are required, is a compile error. [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him, 2:19:54] [@jblow-stream-2021-11-21-cutting-down-trees, 2:30:08]

A call that names an argument with no matching parameter is rejected. [@valigo-2025-02-03-jai-programming-hunting-bugs-my-gaming, 2:33:39]

Passing a pointer to a fixed array where a variable-sized array argument is expected is reported as an error. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:26:11]

The compiler rejects passing a relative string directly as a procedure argument. [@jblow-2019-04-07-compiler-programming-rant-polymorphic-intrinsics, 0:39:29]

Overloading a parameterized type is an error. [@jblow-2015-08-05-demo-bounds-check-here-strings-overloading, 1:08:05]
