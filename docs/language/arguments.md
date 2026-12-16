# Parameters and arguments

Parameters, default and named arguments, varargs and how arguments are passed.

## Declaring parameters

Procedures declare parameters, and each call supplies arguments for them. Argument lists accept comma-separated declarations, but a semicolon is not valid inside a parameter declaration. A parameter is declared as a name, a colon, and a type, and a pointer type is written with `*` before the type name. The example below declares a pointer parameter `vp` and a `float` parameter `dt`. [@jblow-stream-2021-11-12-compiler-fixprovements, 0:22:40] [@jblow-stream-2019-01-29-compiler-livestream-fixing-bugs-small-tasks, 0:42:30] [@jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe, 0:49:48] [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 0:19:22] [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0, 0:28:37]

```jai
draw_hud :: (vp: *Viewpoint, dt: float) {
```

A `$` written before a parameter's type makes that parameter polymorphic. The example below gives the parameter `count` the type `$32`. [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 7:10:02]

```jai
count: $32
```

A procedure can take an array as an argument, and an array-view parameter accepts a fixed-size array or a dynamic array, so a single procedure covers both. A procedure can be passed as an argument to another procedure. The example below passes `B` to `A`, which calls the procedure it receives with the value 5. [@nuno-afonso-2020-01-10-joy-programming-jai-part-5-functions, 0:17:50] [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 1:44:51] [@reddit-2023-07-11-doeswill-jai-have-interfacetrait-types-doeswill-jrjtn90]

```jai
A :: (proc : (int) -> int) -> int {
    return proc(5);
}

B :: (arg : int) -> int {
    return arg + 1;
}

A(B);
```

A procedure declaration contains an arguments block. Baking moves the arguments held there into a constants block. A procedure can have several out parameters, and their number can be verified via `out_params.count`. [@jblow-stream-2019-01-29-compiler-debugging-plus-coolio-eye-tracker, 0:35:31] [@judah-2024-07-03-random-compile-time-bindings-generator-jai, 0:51:21]

## Compile-time and type parameters

A procedure parameter whose name is prefixed with `$` is a compile-time parameter. Such an argument makes the procedure non-polymorphic, and each function the compiler produces fixes the parameter to `false` or `true` when the argument is Boolean. The compiler can tell whether an argument is constant. A Boolean compile-time parameter lets the compiler compile out parts of a procedure. The example below declares a `float64` parameter `x` and a compile-time `bool` parameter `IS_SIN`. [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 2:17:01] [@jblow-stream-2020-06-22-game-programming-animation-related-stuff-7, 1:19:17] [@jblow-stream-2021-11-01-compilers-can-compile-programs, 0:15:01] [@jblow-2018-02-05-super-stream-sunday-more-compiler-debugging, 0:54:13]

```jai
sin_or_cos :: (x: float64, $IS_SIN: bool) -> float64
```

Types count as first-class values, so a function may receive one as an argument, and a call may supply a type as its argument. A parameter declared with the type `type` receives a type value, which must be fixed during compilation, and the body of the procedure can declare variables of that type. A value created from such a parameter needs its type fixed during compilation. When the compiler knows such a type during compilation, it can fold the parameter into a constant, and the effect on the return type goes with it. [@valigo-2026-01-27-worst-thing-about-writing-c, 0:18:42] [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1, 2:06:06] [@jblow-stream-2020-06-22-compiler-lets-documenting, 2:43:00] [@jblow-stream-2021-07-21-discussion-about-notes, 0:51:44] [@jblow-stream-2019-01-29-new-years-streamve-compiler-programming, 2:23:56]

## Implicit context

Each procedure receives a runtime context as its implicit first parameter, and that context supplies procedures for allocation and logging. A double comma after a call's arguments sets changes to the global context that apply to that call. A call whose context substitutes a pool allocator makes its allocations through that pool. [@jblow-2024-09-16-compiler-q-september-2024, 0:08:00] [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 2:19:38] [@tsoding-daily-2026-06-11-stealing-ideas-from-nixos, 1:22:16] [@tsoding-daily-2026-06-11-stealing-ideas-from-nixos, 1:22:30]

## Struct parameters

A struct can take parameters, and its parameter list has the same shape as a procedure's parameter list. Parameter-list syntax on a struct declares parameters for that struct and does not make the struct a procedure. Parameter values can be of any kind, and one or more parameters may have default values. [@jblow-2016-03-17-demo-structs-parameters, 0:02:50] [@jblow-2020-03-30-discussion-making-programming-language-parsers, 0:29:34] [@jblow-stream-2021-03-21-morning-compiler-programming, 4:20:16] [@jblow-2017-05-27-q-switch-location, 0:16:20] [@episode-7-unions-2026-11-24-learning-jai-programming, 0:18:42]

Values supplied as struct parameters are settled during compilation, so they cannot change at run time and must be constant. A struct's array length may depend on a parameter, and such a parameter has to be known while compiling. A procedure argument may be a pointer to a struct whose size is not yet known for type checking. Overloads of parameterized types are unsupported, and trying one is an error. [@jblow-2016-03-17-demo-structs-parameters, 0:03:26] [@jblow-stream-2021-12-10-documenting-continued, 0:38:01] [@jblow-2016-03-17-demo-structs-parameters, 0:03:19] [@jblow-stream-2020-06-22-programming-discussion-making-programming, 1:10:08] [@jblow-stream-2019-09-04-working-that-compiler-stuff-2, 0:31:41] [@jblow-2015-08-05-demo-bounds-check-here-strings-overloading, 1:08:05]

## Struct arguments

Arguments of a struct are evaluated during compilation in every case, so a `$` is not needed before them. For a struct, the arguments block is identical to the constants block, since its arguments are always constant. A struct argument list may not refer to `this`, because that would form a circular dependency. A default value may be an expression written in the struct's argument block, and that expression stays unbound. [@jblow-stream-2019-09-04-learning-design-patterns-webscale-big-data, 3:22:40] [@jblow-2018-05-27-compiler-debugging-experimenting-eye-tracker, 0:26:32] [@jblow-stream-2022-03-15-delivering-value-people, 1:12:54] [@jblow-stream-2022-01-23-chadly-sector, 1:44:37]

## Passing arguments

A struct argument travels by value unless the caller intends to change it. Internally, a by-value struct can be a pointer, yet the procedure is unable to modify it: a parameter is read-only inside the procedure, and assigning to it is an error. [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:05:05] [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:06:30] [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2, 3:09:01]

Arguments of up to eight bytes are passed by value. Arguments larger than eight bytes may be handed over by reference, and in the language's semantics those references do not behave as pointers. In C terms, a large struct parameter is comparable to a const reference. Code that modifies a by-reference large struct is expected to draw an error from the compiler. [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:03:12] [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:04:09] [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:04:19]

## Argument matching

Struct arguments can be supplied by name, and when a call uses named arguments the compiler sorts them. A call that names an argument with no matching parameter in the called procedure is rejected. No automatic conversion takes place between integer and float arguments of a polymorphic call. Compile-time results may be handed to a procedure that is invoked with `run`. [@jblow-2017-06-27-polymorphism-cleanup-5, 0:15:58] [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 1:33:15] [@valigo-2025-02-03-jai-programming-hunting-bugs-my-gaming, 2:33:39] [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:06:30] [@jblow-stream-2019-01-29-animation-enhancements-variables-turning-change, 1:53:40]

When a parameter has an enum type, the argument written with a leading dot is inferred as a value of that enum. Struct values given as procedure arguments can be inferred too. The example below defines the enum `Foo` and passes `.A` to a procedure whose parameter has type `Foo`. [@reddit-2025-05-16-why-dont-jai-users-share-their-msn1uew]

```jai
Foo :: enum
{
A;
B;
}

bar :: (foo : Foo) {}
bar(.A);
```

## Argument errors

The compiler reports an error for a call that leaves out a required argument, including a call that gives one argument to a procedure requiring two. A fixed array given through a pointer to a parameter of variable size is reported as a compiler error, not an internal failure. Relative strings cannot be supplied straight into a procedure call, and the compiler rejects them. Inside the procedure, a fixed-size array received as a parameter is not modifiable. [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him, 2:19:54] [@jblow-stream-cutting-down-trees, 2:30:08] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:26:11] [@jblow-2019-04-07-compiler-programming-rant-polymorphic-intrinsics, 0:39:29] [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:02:03]

## Variable arguments

For a type-safe variable-argument procedure, the compiler places each argument into an `any` struct that the procedure can query. A 64-byte static array given to a variable-argument routine is expected to be converted into an unknown-size array, with a count passed rather than all of its bytes. [@jblow-2015-05-06-replacing-printf, 0:03:50] [@jblow-2017-10-05-compiler-debugging-3, 0:00:38]

## Module parameters

### Declaration

`#module_parameters` declares module parameters, each with a name and optionally a type and a default value. A module parameter may hold a struct, an enum value, an integer, or a type, and may be an enum with named members. A parameter may take a default with `:=`. The example below gives `DEBUG_MODE` a default of `false` and declares `CACHE_LINE_SIZE` as a `$32` parameter with default `64`. [@jblow-stream-2019-01-29-libraries-discussion, 1:48:45] [@jblow-stream-2021-03-29-compiler-thread-stuff, 4:27:11] [@jblow-stream-2022-07-18-line-must-be-drawn-here, 0:34:01] [@jblow-stream-2025-03-19-overtime-contingency-protocol, 1:16:50]

```jai
#module_parameters (DEBUG_MODE := false, CACHE_LINE_SIZE : $32 = 64);
```

### Scope and evaluation

Module parameter declarations are in their own higher scope, so they never rely on the module's other variables. The module may define its parameter types, and other code can obtain those types before the rest of the module is compiled. [@jblow-stream-2023-11-01-nightpiler, 1:25:19] [@jblow-stream-2023-11-01-nightpiler, 1:24:47]

Module parameters are evaluated during compilation, which lets the module shape its code from their values. The body of a module with parameters stays uncompiled until values for those parameters are given. Values of module parameters are not inferred before the common code runs. [@jblow-stream-2019-01-29-libraries-discussion, 1:48:32] [@jblow-stream-2019-01-29-libraries-discussion, 1:26:13] [@jblow-stream-2023-10-22-delivering-value-people, 0:15:23]

### Imports

Two `#import` directives with the same argument list are deduplicated, whereas those whose argument lists differ are kept apart. A module that has parameters can be imported. [@jblow-stream-2021-07-02-making-thing, 0:26:08] [@jblow-stream-2021-07-02-making-thing, 2:47:21]

## Program parameters

A `#module_parameters` directive may hold a second parameter list, which is optional. The second list designates program parameters, which the main program sets once. The example below leaves the first list empty and gives defaults to two parameters in the second list. [@jblow-stream-2021-07-02-making-thing, 0:28:04] [@jblow-stream-2021-07-02-making-thing, 0:29:16]

```jai
#module_parameters () (MEMORY_DEBUGGER := false, ENABLE_ASSERT := true);
```

A module can make use of a program parameter that the main program sets, and importing modules never have to know about or expose it. Submodules implicitly use the values of program parameters when they import other modules. [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him, 0:47:51] [@jblow-stream-2021-07-02-making-thing, 1:00:26]
