# Build programs

The trace is switched on in the code, by a call with `calc_trace = true`, so turning it on for one build means editing `main.jai`. The metaprogram from [Metaprograms](metaprograms.md) also writes its executable into the project folder, ignores `--release`, and reports nothing about what it built. A build program is a metaprogram that decides these things: it reads a setting from the command line, turns it into constants, puts the executable where a packaging step expects it, and reports what was written. Because it is Jai, those decisions are ordinary code.

A [build profile](build-profiles.md) covers what most projects need from a build, optimized or not, checked or not. This chapter is for what it doesn't, and [Build recipes](build-recipes.md) collects the common jobs.

## Arguments for the build

Words after a lone `-` on the command line go to the build program instead of the compiler. It reads them from `compile_time_command_line` in its own build options. The build turns a `trace` argument into a constant, and records every argument in a string. `main.jai` declares both as placeholders and uses them:

```jai fragment program=../examples/build-programs/calc/main.jai
SHOW_TOKENS :: false;

// TRACE and BUILT_WITH come from build.jai.
#placeholder TRACE;
#placeholder BUILT_WITH;
```

```jai fragment program=../examples/build-programs/calc/main.jai
main :: () {
    print("calc built with: %\n", BUILT_WITH);

    variables := Variable.[.{ "width", 12 }, .{ "height", 5 }];
    result, error := calculate("2 * max(width, height)", variables,, allocator = temp, calc_trace = TRACE);
    if error print("%\n", error);
    else print("2 * max(width, height) = %\n", result);
}
```

> [!SPECULATIVE]

A placeholder can also be an argument of an `#import`, so a build setting can reach a module's parameters. `Calc :: #import "Calc"(SHOW_TOKENS = TRACE);` waits until the build program defines `TRACE`, then imports `Calc` with that value.

The build program adds the constants as source text, the way it adds `FUNCTIONS`. It also sends the executable to `bin/` and prints a line when the compiler has written it. Here is the start of `build.jai`, with the new lines in it:

```jai fragment program=../examples/build-programs/first/calc/build.jai
build :: () {
    set_build_options_dc(.{ do_output = false });

    // Words after `-` on the command line are the build program's own.
    arguments := get_build_options().compile_time_command_line;
    trace := array_find(arguments, "trace");

    w := compiler_create_workspace("calc");
    options := get_build_options(w);
    options.output_executable_name = "calc";
    options.output_path = "bin";
    set_build_options(options, w);

    compiler_begin_intercept(w);
    add_build_file("main.jai", w);
    add_build_string(tprint("TRACE :: %;\nBUILT_WITH :: \"%\";\n", trace, join(..arguments, " ",, temp)), w);
```

The message loop from [Metaprograms](metaprograms.md) stays, with one more test in its `.PHASE` case:

```jai fragment program=../examples/build-programs/first/calc/build.jai
                if phase.phase == .TYPECHECKED_ALL_WE_CAN && !written {
                    written = true;
                    add_build_string(function_table(builtins), w);
                }

                if phase.phase == .POST_WRITE_EXECUTABLE print("build.jai: wrote %\n", phase.executable_name);
```

Build it with an argument. The first try fails, because the build program uses `join` without importing it:

```console cwd=../examples/build-programs/first/calc fails
$ jacket run - trace
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  front end                8.1 ms  100%
× failed in front end after 0.21 s  1 error

error[unknown-identifier]: unknown identifier `join`
   ╭─[build.jai:19:75]
18 │     add_build_file("main.jai", w);
19 │     add_build_string(tprint("TRACE :: %;\nBUILT_WITH :: \"%\";\n", trace, join(..arguments, " ",, temp)), w);
   ·                                                                           ━━━━ not found in this scope
20 │
   ╰─
   = help: `join` is declared in the `String` module: add `#import "String";` to this file
   = help: other modules that declare `join`: `Extensions/Text`, `Extensions/File`
```

A build program is compiled like any other program, so its mistakes are reported the same way. `join` lives in the `String` module. Add the import under the other two:

```jai fragment program=../examples/build-programs/calc/build.jai
#import "Basic";
#import "Compiler";
#import "String";
```

```console cwd=../examples/build-programs/calc
$ jacket run - trace fast
❯ calc  aarch64-apple-darwin · jaic 0.47.0
build.jai: wrote bin/calc
  build.jai                 25 ms   37%  build script
    compile                8.7 ms   13%
    run                     16 ms   24%
  calc                      43 ms   63%
    parse                  1.1 ms    2%
    type check              10 ms   15%
    compile-time code      5.9 ms    9%
    codegen                6.2 ms    9%  cranelift 0.134.4 · 10 threads
    link                    20 ms   29%  ld 27106.1 (Apple)
  output                 bin/calc
✓ built debug [unoptimized] in 0.07 s
  running    bin/calc
calc built with: trace fast
  2 MULTIPLY 12 -> 24
2 * max(width, height) = 24
```

`jacket run` found the executable in `bin/` because the compiler reports the file it wrote. Without the `trace` argument, `TRACE` is false and the program prints only the answer.

## Build programs and profiles

`jacket run --release` asks for an optimized build without runtime checks. The build program creates its own workspace and sets its options itself:

```console cwd=../examples/build-programs/calc warns
$ jacket run --release - trace
❯ calc  aarch64-apple-darwin · jaic 0.47.0
build.jai: wrote bin/calc
  build.jai                 28 ms   39%  build script
    compile                9.7 ms   13%
    run                     18 ms   25%
  calc                      44 ms   61%
    parse                  1.1 ms    1%
    type check              11 ms   15%
    compile-time code      6.0 ms    8%
    codegen                7.0 ms   10%  cranelift 0.134.4 · 10 threads
    link                    19 ms   26%  ld 27106.1 (Apple)
  output                 bin/calc
✓ built debug [unoptimized] in 0.07 s  1 warning

warning[unapplied-build-profile]: build profile `release` reached no workspace that wrote output
help: call `apply_build_profile(*options)` from `Extensions/Build_Profile` on the options of the workspace that builds the program, before `set_build_options`
note: the workspaces that wrote output had their options set by a metaprogram that did not call `apply_build_profile`, so they built with its settings

  running    bin/calc
calc built with: trace
  2 MULTIPLY 12 -> 24
2 * max(width, height) = 24
```

The program ran, but it was built with the build program's own options: unoptimized and checked. The compiler noticed that the profile reached no workspace that wrote a program, and the warning says how to fix it.

`Extensions/Build_Profile` holds the settings the command line chose. `apply_build_profile` writes them into a `Build_Options`, and fields set after it win, so the program's own name and `bin/` folder stay. The module also replaces the message loop: `wait_for_build` waits for the workspace to finish and hands each message to a procedure in a `Build_Hooks`, with a `data` pointer the procedures share. The build program becomes:

```jai fragment program=../examples/build-programs/release/calc/build.jai
#import "Basic";
#import "Compiler";
#import "String";
#import "Extensions/Build_Profile";

// What the hooks share while the program builds.
State :: struct {
    w: Workspace;
    builtins: [..] string;
    written: bool;
}

build :: () {
    set_build_options_dc(.{ do_output = false });

    // Words after `-` on the command line are the build program's own.
    arguments := get_build_options().compile_time_command_line;
    trace := array_find(arguments, "trace");

    state: State;
    state.w = compiler_create_workspace("calc");
    options := get_build_options(state.w);
    // The settings of `--release` or `--profile NAME`. Fields set after this win.
    apply_build_profile(*options);
    options.output_executable_name = "calc";
    options.output_path = "bin";
    set_build_options(options, state.w);

    compiler_begin_intercept(state.w);
    add_build_file("main.jai", state.w);
    add_build_string(tprint("TRACE :: %;\nBUILT_WITH :: \"%\";\n", trace, join(..arguments, " ",, temp)), state.w);

    wait_for_build(state.w, .{ data = *state, typechecked = collect_builtins, phase = on_phase });
}

collect_builtins :: (message: *Message_Typechecked, data: *void) {
    state := cast(*State) data;

    for message.procedure_headers {
        header := it.expression;
        for header.notes {
            if it.text != "builtin" continue;
            _, has_prefix := calc_name(header.name);
            if !has_prefix {
                compiler_report(tprint("`%` is marked @builtin, so its name must start with `%`", header.name, PREFIX), make_location(header));
            }
            array_add(*state.builtins, copy_string(header.name));
        }
    }
}

on_phase :: (message: *Message_Phase, data: *void) {
    state := cast(*State) data;

    if message.phase == .TYPECHECKED_ALL_WE_CAN && !state.written {
        state.written = true;
        add_build_string(function_table(state.builtins), state.w);
    }

    if message.phase == .POST_WRITE_EXECUTABLE print("build.jai: wrote %\n", message.executable_name);
}
```

`function_table`, `PREFIX` and `calc_name` follow, unchanged.

```console cwd=../examples/build-programs/release/calc
$ jacket run --release - trace
❯ calc  aarch64-apple-darwin · jaic 0.47.0
build.jai: wrote bin/calc
  build.jai                 35 ms   14%  build script
    compile                 11 ms    5%
    run                     24 ms   10%
  calc                     210 ms   86%
    parse                  1.1 ms   <1%
    type check              10 ms    4%
    compile-time code      5.5 ms    2%
    codegen                148 ms   60%  llvm 23.1.7 · 10 threads
    link                    18 ms    7%  ld 27106.1 (Apple)
    debug info              28 ms   11%
  output                 bin/calc
✓ built optimized in 0.25 s
  running    bin/calc
calc built with: trace
  2 MULTIPLY 12 -> 24
2 * max(width, height) = 24
```

The warning is gone, and `bin/calc` is now an optimized build without runtime checks.

The `build.jai` that `jacket new` writes calls `apply_build_profile` too. [Build recipes](build-recipes.md) has the other chores of a build program, such as copying data files beside the executable and stripping symbols, and [Build_Profile](../extensions/build-profile.md) lists every procedure.

## What the compiler tells a build program

`POST_WRITE_EXECUTABLE` is one of the phases a build passes through. Before it comes `PRE_WRITE_EXECUTABLE`, and after the program is written a build program can do anything a program can: copy data files next to the executable, sign it, or run it. `Message_Phase` carries the path of the file written (`bin/calc.exe` for a Windows target, `bin/calc` elsewhere; a dynamic library gets `.dll`, `.so` or `.dylib`, unless `append_executable_filename_extension` is off) and the object files and libraries it was linked from.

The fields of `Build_Options` cover the rest: `output_path` and `output_executable_name` as above, `import_path`, the target `os_target` and `cpu_target`, and the backend's optimization settings. [Build options](../spec/modules/build-system.md) describes each one and when it may still change, and [Workspaces and plugins](../spec/compile-time/workspaces.md) lists every message.

That completes the calculator: a module-sized evaluator that checks its own answers while compiling, finds its builtins with a metaprogram and builds with options from the command line.
