# Build programs

A [build profile](build-profiles.md) covers what most projects need from a build: optimized or not, checked or not. Some programs need their build to make decisions: read a setting from the command line, turn it into constants, put the executable where a packaging step expects it, or report what was written. A build program is the [metaprogram](metaprograms.md) that does this, and because it is Jai, those decisions are ordinary code.

## Arguments for the build

Words after a lone `-` on the command line go to the build program instead of the compiler. It reads them from `compile_time_command_line` in its own build options. This one turns a `loud` argument into a constant the program can test with `#if`, and records every argument in a string:

```jai fragment
// greeter/main.jai
#import "Basic";

// LOUD and BUILT_WITH come from build.jai.
#placeholder LOUD;
#placeholder BUILT_WITH;

main :: () {
    #if LOUD print("HELLO!\n");
    else print("hello\n");
    print("built with: %\n", BUILT_WITH);
}
```

The build program adds the constants as source text, the way `COMMANDS` was added in [Metaprograms](metaprograms.md). It also sends the executable to `bin/` and prints a line when the compiler has written it:

```jai fragment
// greeter/build.jai
#import "Basic";
#import "Compiler";

build :: () {
    set_build_options_dc(.{ do_output = false });

    // Words after `-` on the command line are the build program's own.
    arguments := get_build_options().compile_time_command_line;
    loud := array_find(arguments, "loud");

    w := compiler_create_workspace("greeter");
    options := get_build_options(w);
    options.output_executable_name = "greeter";
    options.output_path = "bin";
    set_build_options(options, w);

    compiler_begin_intercept(w);
    add_build_file("main.jai", w);
    add_build_string(tprint("LOUD :: %;\nBUILT_WITH :: \"%\";\n", loud, join(..arguments, " ",, temp)), w);

    while true {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;

        if message.kind == .PHASE {
            phase := cast(*Message_Phase) message;
            if phase.phase == .POST_WRITE_EXECUTABLE print("build.jai: wrote %\n", phase.executable_name);
        }
    }

    compiler_end_intercept(w);
}

#run build();
```

Build it with an argument:

```console cwd=../examples/build-programs/first/greeter
$ jacket run - loud
   Compiling greeter (build.jai)
build.jai:19:73: error[unknown-identifier]: unknown identifier `join`
        add_build_string(tprint("LOUD :: %;\nBUILT_WITH :: \"%\";\n", loud, join(..arguments, " ",, temp)), w);
                                                                            ^^^^
help: `join` is declared in the `String` module: add `#import "String";` to this file
```

A build program is compiled like any other program, so its mistakes are reported the same way. `join` lives in the `String` module. Add the import under the other two:

```jai fragment
// greeter/build.jai
#import "Basic";
#import "Compiler";
#import "String";
```

```console cwd=../examples/build-programs/greeter
$ jacket run - loud fast
   Compiling greeter (build.jai)
build.jai: wrote bin/greeter
    Finished debug [unoptimized] in 0.07s
     Running `bin/greeter`
HELLO!
built with: loud fast
```

`jacket run` found the executable in `bin/` because the compiler reports the file it wrote. Without the argument, `LOUD` is false and the `#if` keeps the quiet branch.

## What the compiler tells a build program

`POST_WRITE_EXECUTABLE` is one of the phases a build passes through. Before it comes `PRE_WRITE_EXECUTABLE`, and after the program is written a build program can do anything a program can: copy data files next to the executable, sign it, or run it. `Message_Phase` carries the executable's name and the object files and libraries it was linked from.

The fields of `Build_Options` cover the rest: `output_path` and `output_executable_name` as above, `import_path`, the target `os_target` and `cpu_target`, and the backend's optimization settings. [Build options](../metaprogramming/build-options.md) describes each one and when it may still change, and [Workspaces and plugins](../metaprogramming/workspaces.md) lists every message.
