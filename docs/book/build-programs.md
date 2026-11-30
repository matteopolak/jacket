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
   Toolchain jaic 0.42.0, debug profile, aarch64-apple-darwin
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
   Toolchain jaic 0.42.0, debug profile, aarch64-apple-darwin
   Compiling greeter (build.jai)
     Backend cranelift 0.134.4
build.jai: wrote bin/greeter
    Finished debug [unoptimized] in 0.24s
     Running `bin/greeter`
HELLO!
built with: loud fast
```

`jacket run` found the executable in `bin/` because the compiler reports the file it wrote. Without the argument, `LOUD` is false and the `#if` keeps the quiet branch.

## Build programs and profiles

`jacket run --release` asks for an optimized build without runtime checks. The greeter's build program creates its own workspace and sets its options itself:

```console cwd=../examples/build-programs/greeter
$ jacket run --release - loud
   Toolchain jaic 0.42.0, release profile, aarch64-apple-darwin
   Compiling greeter (build.jai)
     Backend cranelift 0.134.4
build.jai: wrote bin/greeter
warning[unapplied-build-profile]: build profile `release` reached no workspace that wrote output
note: the workspaces that wrote output had their options set by a metaprogram that did not call `apply_build_profile`, so they built with its settings
help: call `apply_build_profile(*options)` from `Extensions/Build_Profile` on the options of the workspace that builds the program, before `set_build_options`

    Finished optimized in 0.23s
     Running `bin/greeter`
HELLO!
built with: loud
```

The program ran, but it was built with the build program's own options: unoptimized and checked. The compiler noticed that the profile reached no workspace that wrote a program, and the warning names the fix.

`Extensions/Build_Profile` holds the settings the command line chose. `apply_build_profile` writes them into a `Build_Options`, and fields set after it win, so the greeter's own name and `bin/` folder stay. The module also replaces the message loop: `wait_for_build` waits for the workspace to finish and hands each phase message to a procedure:

```jai fragment
// greeter/build.jai
#import "Basic";
#import "Compiler";
#import "String";
#import "Extensions/Build_Profile";

build :: () {
    set_build_options_dc(.{ do_output = false });

    // Words after `-` on the command line are the build program's own.
    arguments := get_build_options().compile_time_command_line;
    loud := array_find(arguments, "loud");

    w := compiler_create_workspace("greeter");
    options := get_build_options(w);
    // The settings of `--release` or `--profile NAME`. Fields set after this win.
    apply_build_profile(*options);
    options.output_executable_name = "greeter";
    options.output_path = "bin";
    set_build_options(options, w);

    compiler_begin_intercept(w);
    add_build_file("main.jai", w);
    add_build_string(tprint("LOUD :: %;\nBUILT_WITH :: \"%\";\n", loud, join(..arguments, " ",, temp)), w);

    wait_for_build(w, .{ phase = report_written });
}

report_written :: (message: *Message_Phase, data: *void) {
    if message.phase == .POST_WRITE_EXECUTABLE print("build.jai: wrote %\n", message.executable_name);
}

#run build();
```

```console cwd=../examples/build-programs/release/greeter
$ jacket run --release - loud
   Toolchain jaic 0.42.0, release profile, aarch64-apple-darwin
   Compiling greeter (build.jai)
     Backend llvm 23.1.6
build.jai: wrote bin/greeter
    Finished optimized in 0.43s
     Running `bin/greeter`
HELLO!
built with: loud
```

The warning is gone, and `bin/greeter` is now an optimized build without runtime checks.

The `build.jai` that `jacket new` writes calls `apply_build_profile` too. The module has the other chores of a build program: `copy_next_to_output` puts data files beside the executable, `strip_symbols` and `add_linker_arguments` change how it is linked, and `output_file` names the file the compiler will write, with `.exe` on Windows. [Build_Profile](../extensions/build-profile.md) lists them.

## What the compiler tells a build program

`POST_WRITE_EXECUTABLE` is one of the phases a build passes through. Before it comes `PRE_WRITE_EXECUTABLE`, and after the program is written a build program can do anything a program can: copy data files next to the executable, sign it, or run it. `Message_Phase` carries the executable's name and the object files and libraries it was linked from.

The fields of `Build_Options` cover the rest: `output_path` and `output_executable_name` as above, `import_path`, the target `os_target` and `cpu_target`, and the backend's optimization settings. [Build options](../metaprogramming/build-options.md) describes each one and when it may still change, and [Workspaces and plugins](../metaprogramming/workspaces.md) lists every message.
