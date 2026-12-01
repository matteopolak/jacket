# Running code while compiling

The Jai compiler can run any Jai code while it compiles. There is no separate macro language, `constexpr` subset or build-script language: the procedures you call at run time can also compute a table, check an assumption or write new declarations before the program exists. This chapter covers the directives that do it: `#run`, `#assert`, `#if` and `#insert`.

## `#run`

`#run` runs an expression during compilation and puts the result into the program as a constant:

```jai
#import "Basic";

fibonacci :: (n: int) -> int {
    a, b := 0, 1;

    for 1..n {
        next := a + b;
        a = b;
        b = next;
    }

    return a;
}

FIB_50 :: #run fibonacci(50);

FIRST_TEN :: #run -> [10] int {
    table: [10] int;
    for *table it.* = fibonacci(it_index);
    return table;
};

main :: () {
    print("fibonacci(50) is %\n", FIB_50);
    print("the first ten: %\n", FIRST_TEN);
}
```

`fibonacci` is a normal procedure. `main` could call it too. When `#run` calls it, the compiler runs it in its interpreter and stores the number, so the finished program contains `12586269025` and no loop. The `-> [10] int { ... }` form is a procedure written in place, for a value that takes a few lines to compute.

A `#run` can print. That output appears while compiling, before the program runs:

```jai
#import "Basic";

#run print("this prints while compiling\n");

main :: () {
    print("this prints when the program runs\n");
}
```

## Checking assumptions

`#assert` stops the build when a condition known at compile time is false. It is the place to write down an assumption another part of the code depends on, such as the size of a struct written to a file:

```jai compile_fail
#import "Basic";

Header :: struct {
    magic: u32;
    version: u16;
    flags: u16;
    length: u32;
}

#assert size_of(Header) == 8, "Header must stay 8 bytes, the file format depends on it";

main :: () {
    print("% bytes\n", size_of(Header));
}
```

Someone added `length` and broke the format. The build says so, at the assertion, instead of a reader of old files finding out. Remove `length` and the program builds.

## Choosing code with `#if`

`#if` takes a constant condition, keeps one branch and drops the other before type checking. The dropped branch may name procedures that do not exist for this target, so `#if OS == .WINDOWS` is how code picks a system API. Unlike a runtime `if`, `#if` does not open a scope: a declaration in the kept branch is declared in the surrounding scope, at file level too:

```jai
#import "Basic";

#if OS == .WASM {
    PLATFORM :: "a WebAssembly runtime";
    PATH_SEPARATOR :: "/";
} else #if OS == .WINDOWS {
    PLATFORM :: "Windows";
    PATH_SEPARATOR :: "\\";
} else {
    PLATFORM :: "a Unix-like system";
    PATH_SEPARATOR :: "/";
}

main :: () {
    print("running on %, separator '%'\n", PLATFORM, PATH_SEPARATOR);
}
```

Examples in this book run in your browser as WebAssembly, so the first branch is the one compiled here. `OS` and `CPU` describe the target; a build for another machine ([Other targets](other-targets.md)) compiles the branch for that machine. Any constant works as a condition, including one a `#run` computed and the module parameters of [Files and modules](modules.md).

## Writing code with `#insert`

`#insert` takes a string or a piece of code and compiles it as if you had typed it in that place. Together with `#run` it lets a procedure write declarations:

```jai
#import "Basic";

directions :: string.["north", "east", "south", "west"];

turn_procedures :: () -> string {
    builder: String_Builder;

    for directions {
        next := directions[(it_index + 1) % directions.count];
        print_to_builder(*builder, "turn_right_from_% :: () -> string { return \"%\"; }\n", it, next);
    }

    return builder_to_string(*builder);
}

#insert #run turn_procedures();

main :: () {
    print("%\n", turn_right_from_north());
    print("%\n", turn_right_from_west());
}
```

`turn_procedures` returns four declarations as text, and `#insert` compiles them. Error messages point into the generated text, so use string generation only when a polymorphic procedure or a `#if` can't do the job.

## Code values and metaprograms

`#insert` also takes a `Code` value: a piece of syntax that has been parsed but not compiled into the program yet. Procedures that take and insert code are macros, and they are the subject of [Macros and custom iteration](macros.md). Generating code from the description of a type, which `type_info` gives, is in [Type info and generated code](type-info.md), and [Compile-time execution](../metaprogramming/compile-time-execution.md) covers what a `#run` may and may not do.

`#run` can also take over the build itself: choose what to compile, set the compiler's options and read every declaration as it is checked. A program that does this is a metaprogram ([Metaprograms](metaprograms.md)).
