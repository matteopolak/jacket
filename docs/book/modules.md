# Files and modules

Every program so far has been one file that starts with `#import "Basic"`. `Basic` is a module: a set of Jai files compiled together under one name. This chapter splits a program across files, writes a module of its own, and decides what that module shows to the code that imports it.

## Importing a module

`#import "Name"` makes a module's exported names visible in the file that wrote it. Giving the import a name keeps those names behind a prefix instead:

```jai
#import "Basic";
Math :: #import "Math";

main :: () {
    print("%\n", Math.sqrt(2.0));
    print("%\n", Math.PI);
}
```

A named import is useful when two modules both have a `sqrt`, or when you want a reader to see where a name comes from. The [module list](../../stdlib/) shows everything the standard library has.

## Splitting a program into files

A program that grows past one screen can be split with `#load`. The loaded file becomes part of the same module, so its declarations are visible everywhere, as if they had been written in the first file. Here is a program that reports the area of some shapes, in two files:

```jai fragment
// shapes/main.jai
#import "Basic";
#import "Geometry";
#load "report.jai";

main :: () {
    shapes := Shape.[
        .{ kind = .CIRCLE, size = 1 },
        .{ kind = .SQUARE, size = 2 },
    ];

    report(shapes);
}
```

```jai fragment
// shapes/report.jai
report :: (shapes: [] Shape) {
    for shapes print("% of size %: area %\n", it.kind, it.size, area(it));
}
```

`report.jai` uses `print` without importing `Basic` itself. It doesn't need to: `main.jai` imported it, and both files are one module. A path in `#load` is relative to the file that wrote it.

## Writing a module

`Shape` and `area` come from `#import "Geometry"`. The compiler looks for a module first in a `modules` folder next to the importing file, then in the folders passed with `-I` or set in `jacket.toml`, then in the standard library. A module is either `modules/Geometry.jai` or a folder `modules/Geometry/` whose entry is `module.jai`:

```jai fragment
// shapes/modules/Geometry/module.jai
Shape :: struct {
    kind: enum {
        CIRCLE;
        SQUARE;
    };
    size: float;
}

area :: (shape: Shape) -> float {
    if shape.kind == .CIRCLE return PI * squared(shape.size);
    return squared(shape.size);
}

#scope_file

PI :: 3.14159;

squared :: (x: float) -> float {
    return x * x;
}
```

`jacket run` builds and runs a single file when you name it:

```console cwd=../examples/modules/shapes
$ jacket run main.jai
   Compiling shapes (main.jai)
    Finished debug [unoptimized] in 0.06s
     Running `target/out/host/debug/main`
CIRCLE of size 1: area 3.14159
SQUARE of size 2: area 4
```

## Deciding what a module exports

Everything above `#scope_file` is exported. `PI` and `squared` come after it, so only `module.jai` can see them. That keeps helpers from leaking into every program that imports `Geometry`, and leaves you free to rename or remove them later. Try calling `squared` from outside:

```jai fragment
// shapes/private.jai
#import "Basic";
#import "Geometry";

main :: () {
    print("%\n", squared(3));
}
```

```console cwd=../examples/modules/shapes
$ jacket run private.jai
   Compiling shapes (private.jai)
private.jai:5:18: error[unknown-identifier]: unknown identifier `squared`
        print("%\n", squared(3));
                     ^^^^^^^
```

There are three scopes. `#scope_export` is the default and visible to importers. `#scope_module` is visible to every file of the module but not to importers, which is the right place for helpers shared between a module's files. `#scope_file` is visible to one file. A scope directive applies to the declarations after it, until the next one. The [scoping reference](../language/scoping.md) has the details.

## Module parameters

A module can take parameters, set at the import. `#module_parameters` declares them with defaults, and code in the module reads them as constants, often with `#if`:

```jai fragment
// greet/modules/Greet.jai
#module_parameters(LOUD := false);

#import "Basic";

hello :: (name: string) {
    #if LOUD print("HELLO, %!\n", name);
    else print("hello, %\n", name);
}

plain :: () {
    print("plain\n");
}
```

Each set of values makes a separate copy of the module, so one program can import both:

```jai fragment
// greet/main.jai
G :: #import "Greet"(LOUD = true);
using,only(plain) P :: #import "Greet";

main :: () {
    G.hello("you");
    P.hello("you");
    plain();
}
```

```console cwd=../examples/modules/greet
$ jacket run main.jai
   Compiling greet (main.jai)
    Finished debug [unoptimized] in 0.06s
     Running `target/out/host/debug/main`
HELLO, you!
hello, you
plain
```

`using,only(plain)` brings just `plain` into the file unprefixed, while `P.hello` stays behind the name. `using,except(...)` does the opposite. [Modules and imports](../language/modules-and-imports.md) lists every form of `#import`, and [module parameters](../language/module-parameters.md) covers how they are matched.

The next chapter gives a program a `jacket.toml`, which is where a project sets its import folders and the tools that work on it.
