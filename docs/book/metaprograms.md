# Metaprograms

The function table still comes from `FUNCTION_NAMES`, a list kept by hand next to the procedures, and nothing checks that a builtin follows the calculator's conventions. Both need a view of the whole program as it compiles. A metaprogram is a program whose `#run` drives the compiler, where [`#run`](compile-time.md) alone computes values inside one compilation. It chooses which files make up the program, sets the options they are built with, and watches every declaration as it is checked, so it can add code in response. The `build.jai` that `jacket new` creates in [Getting started](getting-started.md) is a metaprogram.

## Workspaces

The compiler keeps each program it builds in a workspace. A metaprogram creates one, sets its options and adds files to it. Here is the `build.jai` from Getting started again:

```jai fragment
// The build metaprogram: `jacket build` compiles this file, and its #run builds the program.
#import "Compiler";
#import "Extensions/Build_Profile";

build :: () {
    // This workspace only runs the build; the program gets one of its own.
    set_build_options_dc(.{ do_output = false });

    w := compiler_create_workspace("hello");
    options := get_build_options(w);
    // The settings of `--release` or `--profile NAME`, and the project's output folder.
    apply_build_profile(*options);
    options.output_executable_name = "hello";
    set_build_options(options, w);

    add_build_file("main.jai", w);
}

#run build();
```

`jacket build` compiles `build.jai`. Its `#run build()` creates a second workspace for the real program, gives it the build profile's settings, sets the executable's name and adds `main.jai`. `set_build_options_dc` with `do_output = false` stops the compiler from also writing `build.jai` out as a program. The `Build_Options` a metaprogram can set include the optimization level, the output folder, the import path and the target. [Build options](../spec/modules/build-system.md) lists them.

## Reading the program as it compiles

A metaprogram that calls `compiler_begin_intercept` gets a message for each step of the build: a file loaded, a batch of declarations type-checked, a phase reached. It can answer by adding code, and the compiler checks that code like the rest.

The builtins are marked with a `@builtin` note, and the table that lists them is gone from `main.jai`. In its place is a `#placeholder`, a declaration that the metaprogram defines while compiling:

```jai fragment program=../examples/metaprograms/calc/main.jai
// build.jai writes this table: every procedure marked @builtin, named without its `builtin_`.
#placeholder FUNCTIONS;
```

At the end of the file, each builtin carries the note:

```jai fragment program=../examples/metaprograms/calc/main.jai
builtin_max :: (args: [] int) -> int {
    best := args[0];
    for args if it > best best = it;
    return best;
} @builtin

builtin_min :: (args: [] int) -> int {
    best := args[0];
    for args if it < best best = it;
    return best;
} @builtin

builtin_abs :: (args: [] int) -> int {
    return ifx args[0] < 0 then -args[0] else args[0];
} @builtin
```

The rest of `main.jai` is the program from [Type info and generated code](type-info.md), with `FUNCTION_NAMES` and its `#insert` removed. The metaprogram collects the marked procedures from each `TYPECHECKED` message. When the compiler reports `TYPECHECKED_ALL_WE_CAN`, everything that doesn't depend on `FUNCTIONS` is checked, so the list is complete, and the metaprogram adds the table as source text. The same loop checks that every marked procedure's name starts with `builtin_`, which the table's names are cut from, and `compiler_report` stops the build at a procedure that breaks the rule:

```jai fragment program=../examples/metaprograms/calc/build.jai
#import "Basic";
#import "Compiler";

build :: () {
    set_build_options_dc(.{ do_output = false });

    w := compiler_create_workspace("calc");
    options := get_build_options(w);
    options.output_executable_name = "calc";
    set_build_options(options, w);

    compiler_begin_intercept(w);
    add_build_file("main.jai", w);

    builtins: [..] string;
    written := false;

    while true {
        message := compiler_wait_for_message();

        if message.kind == {
            case .TYPECHECKED;
                checked := cast(*Message_Typechecked) message;
                for checked.procedure_headers {
                    header := it.expression;
                    for header.notes {
                        if it.text != "builtin" continue;
                        _, has_prefix := calc_name(header.name);
                        if !has_prefix {
                            compiler_report(tprint("`%` is marked @builtin, so its name must start with `%`", header.name, PREFIX), make_location(header));
                        }
                        array_add(*builtins, copy_string(header.name));
                    }
                }

            case .PHASE;
                phase := cast(*Message_Phase) message;
                if phase.phase == .TYPECHECKED_ALL_WE_CAN && !written {
                    written = true;
                    add_build_string(function_table(builtins), w);
                }

            case .COMPLETE;
                break;
        }
    }

    compiler_end_intercept(w);
}

// `FUNCTIONS :: Function.[ .{ "max", builtin_max }, ... ];` for the procedures found.
function_table :: (procedures: [] string) -> string {
    builder: String_Builder;

    append(*builder, "FUNCTIONS :: Function.[\n");
    for procedures print_to_builder(*builder, "    .{ \"%\", % },\n", calc_name(it), it);
    append(*builder, "];\n");

    return builder_to_string(*builder);
}

PREFIX :: "builtin_";

// The calculator's name for a builtin: its procedure's name without PREFIX, and whether it had it.
calc_name :: (procedure: string) -> name: string, has_prefix: bool {
    if procedure.count <= PREFIX.count || string.{ PREFIX.count, procedure.data } != PREFIX return procedure, false;
    return string.{ procedure.count - PREFIX.count, procedure.data + PREFIX.count }, true;
}

#run build();
```

The project's `jacket.toml` sets `build.jai` as its entry, so `jacket run` builds through it:

```console cwd=../examples/metaprograms/calc
$ jacket run
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  build.jai                 21 ms   34%  build script
    compile                9.1 ms   15%
    run                     12 ms   19%
  calc                      41 ms   66%
    parse                  1.0 ms    2%
    type check             9.3 ms   15%
    compile-time code      5.7 ms    9%
    codegen                6.7 ms   11%  cranelift 0.134.4 · 10 threads
    link                    18 ms   29%  ld 27106.1 (Apple)
  output                 calc
✓ built debug [unoptimized] in 0.06 s
  running    calc
max(width, height) - min(width, height) = 7
abs(3 - width) * 2 = 18
max():
  max()
      ^ expected a number
sqrt(4):
  sqrt(4)
  ^^^^ unknown function
Binary_Node
  op: MULTIPLY
  left: Number_Node
    value: 2
  right: Call_Node
    name: max
    args: 
    - Number_Node
        value: 1
    - Binary_Node
        op: SUBTRACT
        left: Number_Node
          value: 5
        right: Number_Node
          value: 1
    - Number_Node
        value: 3
```

Add a procedure with `@builtin` and the calculator can call it, with no other change. The `#assert`s still run the calculator while compiling: they use `FUNCTIONS`, so the compiler checks them after the metaprogram has added it. A builtin that breaks the rule is reported where it is declared:

```jai fragment program=../examples/metaprograms/misnamed/calc/main.jai
double :: (args: [] int) -> int {
    return args[0] * 2;
} @builtin
```

```console cwd=../examples/metaprograms/misnamed/calc fails
$ jacket run
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  build.jai                 17 ms  100%  build script
    compile                8.9 ms   54%
    run                    7.7 ms   46%
× failed in front end after 0.03 s  1 error

error[metaprogram-report]: `double` is marked @builtin, so its name must start with `builtin_`
    ╭─[main.jai:422:1]
421 │
422 │ double :: (args: [] int) -> int {
    · ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
423 │     return args[0] * 2;
    ╰─
    ╭─[build.jai:30:29]
 29 │                         if !has_prefix {
 30 │ …        compiler_report(tprint("`%` is marked @builtin, so its name must start with `%`", header.name, PREFIX), make_location(header));
    ·          ────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────── reported by the metaprogram here
 31 │                         }
    ┆
 69 │
 70 │ #run build();
    · ──────────── while running compile-time code started here
    ╰─
```

The message points at `double` in `main.jai`, with a note at the `compiler_report` that made it. The same loop can check any rule a project cares about, such as "every exported procedure has a doc comment".

## Plugins

A metaprogram written for one project can't be reused easily. A plugin is a module that hooks into a build the same way, written once and switched on from the command line. `jaic main.jai +Name` compiles `main.jai` with the plugin `Name` intercepting it, with no `build.jai` at all. The boards in [Other targets](other-targets.md) are plugins: `--target Mps2_An386` adds `+Extensions/Embedded/Boards/Mps2_An386`, which sets the CPU, the linker script and the start-up code.

[Workspaces and plugins](../spec/compile-time/workspaces.md) describes every message, the plugin hooks and how options reach a plugin, and the [Compiler module](../spec/compile-time/compiler-interface.md) describes the checked syntax tree that messages carry.

The executable above landed in the project folder, not under `target/out/` with the profile's name, because the metaprogram chose its own name and place. [Build programs](build-programs.md) shows how a metaprogram keeps the profile's settings and Jacket's output folder, and [Build recipes](build-recipes.md) has short examples of the usual jobs.
