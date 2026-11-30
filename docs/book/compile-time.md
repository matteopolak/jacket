# Running code while compiling

Most languages split the world in two: the code you write, and a separate language of macros, templates or build scripts that produces code. In Jai the compiler can run ordinary Jai while it compiles. The same procedures you call at run time can compute a table, check an assumption, or write new code, before the program exists.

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

`#if` is the other compile-time check: it keeps one branch and drops the other before type checking, so the dropped branch may use names that don't exist on this machine. `#if OS == .WINDOWS` is how code picks a system API.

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

`turn_procedures` returns four declarations as text, and `#insert` compiles them. Generating code from strings is the bluntest tool there is, and error messages point into the generated text, so reach for it when a polymorphic procedure or a `#if` can't do the job.

## Code as a value

`#code` makes a value of type `Code` out of a piece of syntax, without running it. A macro, a procedure marked `#expand`, can take one and insert it where the macro is called:

```jai
#import "Basic";

step :: (label: string, body: Code) #expand {
    print("start %\n", label);
    #insert body;
    print("end %\n", label);
}

main :: () {
    total := 0;

    step("summing", #code {
        for 1..1000 total += it;
    });
    print("total is %\n", total);
}
```

The inserted block can see `total`, because a macro's code lands in the caller's scope. [Macros and custom iteration](../language/macros-and-custom-iteration.md) shows how macros reach the caller's variables and how `for_expansion` makes `for` work over your own types.

## Looking at types

Every type has a `Type_Info` that describes it: its kind, its size, and for a struct its members. `type_info(T)` returns it, at run time or compile time:

```jai
#import "Basic";

Point :: struct {
    x: float;
    y: float;
    label: string;
}

describe :: ($T: Type) {
    info := type_info(T);
    print("% has % members and takes % bytes\n", T, info.members.count, size_of(T));
    for info.members print("  % at offset %, a %\n", it.name, it.offset_in_bytes, it.type.type);
}

main :: () {
    describe(Point);
}
```

This is how `print` knows how to show a struct it has never seen, and how the `sum` in [Polymorphism](polymorphism.md) rejected strings. [Reflection and type info](../metaprogramming/reflection-and-type-info.md) lists everything a `Type_Info` holds, and [Compile-time execution](../metaprogramming/compile-time-execution.md) covers what a `#run` may and may not do.

`#run` can also take over the build itself: choose what to compile, set the compiler's options and read every declaration as it is checked. That is a metaprogram, the subject of the next chapter.
