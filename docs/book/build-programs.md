# Build programs

To see the calculator's trace we've been editing the source and building again, which is a nuisance for something you want on for one run and off for the next. The build program sits between the command line and the compiler, so it can take the choice from the one and hand it to the other.

## Arguments for the build

Everything after a `-` on the `jacket run` command line belongs to the build program, which reads it from `compile_time_command_line`. It can then add source text to the program it's building, declaring constants that the program only has placeholders for:

```jai fragment program=../examples/build-programs/calc/main.jai
// TRACE and BUILT_WITH come from the build program.
#placeholder TRACE;
#placeholder BUILT_WITH;
```

```jai fragment program=../examples/build-programs/calc/main.jai
    print("calc built with: %\n", BUILT_WITH);

    variables := Variable.[.{ "width", 12 }, .{ "height", 5 }];
    result, error := calculate("2 * max(width, height)", variables, .[],, allocator = temp, calc_trace = TRACE);
```

On the other side, `build.jai` looks for the word `trace` and writes both declarations. We also set `output_path`, so that the executable lands in `bin`. Here's a first attempt:

```jai fragment program=../examples/build-programs/calc/first.jai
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

Running it shows that a build program is compiled like anything else, errors included:

```console cwd=../examples/build-programs/calc fails
$ jacket run first.jai - trace
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  front end                6.9 ms  100%
× failed in front end after 0.23 s  1 error

error[unknown-identifier]: unknown identifier `join`
   ╭─[first.jai:19:75]
18 │     add_build_file("main.jai", w);
19 │     add_build_string(tprint("TRACE :: %;\nBUILT_WITH :: \"%\";\n", trace, join(..arguments, " ",, temp)), w);
   ·                                                                           ━━━━ not found in this scope
20 │
   ╰─
   = help: `join` is declared in the `String` module: add `#import "String";` to this file
   = help: other modules that declare `join`: `Extensions/Text`, `Extensions/File`
```

`join` lives in the `String` module, and `build.jai` has its own imports, separate from the program's. With `#import "String";` added, it goes through:

```console cwd=../examples/build-programs/calc
$ jacket run - trace fast
❯ calc  aarch64-apple-darwin · jaic 0.47.0
build.jai: wrote bin/calc
  build.jai                 23 ms   23%  build script
    compile                7.5 ms    8%
    run                     15 ms   16%
  calc                      76 ms   77%
    parse                  0.8 ms    1%
    type check              11 ms   11%
    compile-time code      6.9 ms    7%
    codegen                6.5 ms    7%  cranelift 0.134.4 · 10 threads
    link                    51 ms   52%  ld 27106.1 (Apple)
  output                 bin/calc
✓ built debug [unoptimized] in 0.10 s
  running    bin/calc
calc built with: trace fast
(2 * max(12, 5))
  2 * 12 -> 24
2 * max(width, height) = 24
```

The line about writing `bin/calc` is ours too. `.PHASE` messages continue after type checking, and one of them arrives once the executable is on disk:

```jai fragment program=../examples/build-programs/calc/build.jai
                if phase.phase == .POST_WRITE_EXECUTABLE print("build.jai: wrote %\n", phase.executable_name);
```

`TRACE` is an ordinary constant once it has been added, so it can go anywhere a constant can.

### A placeholder as a module parameter

> [!SPECULATIVE]

That includes a module's parameters. Importing the calculator as `#import "Calc"(SHOW_TOKENS = TRACE);` lets the same word on the command line turn on the token listing, `#assert` checks and all.

## Build profiles

So far the build program has decided every option itself, and `jacket run --release` has no say in it:

```console cwd=../examples/build-programs/calc warns
$ jacket run --release - trace
❯ calc  aarch64-apple-darwin · jaic 0.47.0
build.jai: wrote bin/calc
  build.jai                 24 ms   37%  build script
    compile                8.0 ms   12%
    run                     16 ms   25%
  calc                      42 ms   63%
    parse                  0.7 ms    1%
    type check              10 ms   16%
    compile-time code      7.3 ms   11%
    codegen                6.7 ms   10%  cranelift 0.134.4 · 10 threads
    link                    17 ms   26%  ld 27106.1 (Apple)
  output                 bin/calc
✓ built debug [unoptimized] in 0.07 s  1 warning

warning[unapplied-build-profile]: build profile `release` reached no workspace that wrote output
help: call `apply_build_profile(*options)` from `Extensions/Build_Profile` on the options of the workspace that builds the program, before `set_build_options`
note: the workspaces that wrote output had their options set by a metaprogram that did not call `apply_build_profile`, so they built with its settings

  running    bin/calc
calc built with: trace
(2 * max(12, 5))
  2 * 12 -> 24
2 * max(width, height) = 24
```

A [build profile](../tools/build-profiles.md) is a named set of compiler settings, `debug` and `release` being built in. jacket passes the chosen one to the build program, and `apply_build_profile` from `Extensions/Build_Profile` copies it into the options you're preparing. Call it before setting your own fields, since whatever is set afterwards wins:

```jai fragment program=../examples/build-programs/calc/release.jai
    state: State;
    state.w = compiler_create_workspace("calc");
    options := get_build_options(state.w);
    // The settings of `--release` or `--profile NAME`. Fields set after this win.
    apply_build_profile(*options);
    options.output_executable_name = "calc";
    options.output_path = "bin";
    set_build_options(options, state.w);
```

## Hooks instead of a loop

The same module can run the message loop for you. `wait_for_build` takes a struct of procedures to call, one per kind of message, along with a pointer that's passed back to each of them, so the variables the loop kept go into a struct of our own:

```jai fragment program=../examples/build-programs/calc/release.jai
// What the hooks share while the program builds.
State :: struct {
    w: Workspace;
    builtins: [..] string;
    calc_import: *Message;
    written: bool;
}
```

```jai fragment program=../examples/build-programs/calc/release.jai
    wait_for_build(state.w, .{ data = *state, import = keep_calc_import, typechecked = collect_builtins, phase = on_phase });
```

Each hook is one case of the loop's switch turned into a procedure. The one for imports keeps the message we'll need later:

```jai fragment program=../examples/build-programs/calc/release.jai
keep_calc_import :: (message: *Message_Import, data: *void) {
    state := cast(*State) data;
    if message.module_name == "Calc" state.calc_import = message;
}
```

```jai fragment program=../examples/build-programs/calc/release.jai
on_phase :: (message: *Message_Phase, data: *void) {
    state := cast(*State) data;

    if message.phase == .TYPECHECKED_ALL_WE_CAN && !state.written {
        state.written = true;
        add_build_string(function_table(state.builtins), state.w, state.calc_import);
    }
```

With the profile applied, the warning is gone and the program is built by the LLVM backend with optimizations:

```console cwd=../examples/build-programs/calc
$ jacket run release.jai --release - trace
❯ calc  aarch64-apple-darwin · jaic 0.47.0
release.jai: wrote bin/calc
  release.jai               92 ms    7%  build script
    compile                9.6 ms    1%
    run                     83 ms    6%
  calc                     1.24 s   93%
    parse                  1.0 ms   <1%
    type check              11 ms    1%
    compile-time code      7.0 ms    1%
    codegen                181 ms   14%  llvm 23.1.7 · 10 threads
    link                   159 ms   12%  ld 27106.1 (Apple)
    debug info             882 ms   66%
  output                 bin/calc
✓ built optimized in 1.34 s
  running    bin/calc
calc built with: trace
(2 * max(12, 5))
  2 * 12 -> 24
2 * max(width, height) = 24
```

That's the end of the language part of the book. The calculator is a module with its own tests, built by a program that collects its functions and takes options from the command line. The chapters after this one are about working with Jacket itself, beginning with [projects](projects.md) and their `jacket.toml`.
