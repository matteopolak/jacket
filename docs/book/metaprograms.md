# Metaprograms

A metaprogram is a program whose `#run` drives the compiler, where [`#run`](compile-time.md) alone computes values inside one compilation. It decides which files make up the program, sets the options they are built with, and watches every declaration as it is checked, so it can write more code in reply. The `build.jai` that `jacket new` wrote in [Getting started](getting-started.md) is a metaprogram.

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

`jacket build` compiles `build.jai`. Its `#run build()` creates a second workspace for the real program, gives it the build profile's settings, names the executable and adds `main.jai`. `set_build_options_dc` with `do_output = false` stops the compiler from also writing `build.jai` out as a program. The `Build_Options` a metaprogram can set include the optimization level, the output folder, the import path and the target. [Build options](../metaprogramming/build-options.md) lists them.

## Reading the program as it compiles

A metaprogram that calls `compiler_begin_intercept` gets a message for each step of the build: a file loaded, a batch of declarations type-checked, a phase reached. It can answer by adding code, and the compiler checks that code like the rest.

This program lets any procedure register itself as a command with a `@command` note. Nothing in `main.jai` lists them. `COMMANDS` is a `#placeholder`, a name the program promises the metaprogram will define:

```jai fragment
// commands/main.jai
#import "Basic";

Command :: struct {
    name: string;
    run: () -> ();
}

// The build program writes this list: every procedure marked @command.
#placeholder COMMANDS;

greet :: () {
    print("hello\n");
} @command

count :: () {
    for 1..3 print("% ", it);
    print("\n");
} @command

main :: () {
    for COMMANDS {
        print("%: ", it.name);
        it.run();
    }
}
```

The metaprogram collects the names from each `TYPECHECKED` message. When the compiler reports `TYPECHECKED_ALL_WE_CAN`, everything that doesn't depend on `COMMANDS` is checked, so the list is complete, and the metaprogram adds it as source text:

```jai fragment
// commands/build.jai
#import "Basic";
#import "Compiler";

build :: () {
    set_build_options_dc(.{ do_output = false });

    w := compiler_create_workspace("commands");
    options := get_build_options(w);
    options.output_executable_name = "commands";
    set_build_options(options, w);

    compiler_begin_intercept(w);
    add_build_file("main.jai", w);

    commands: [..] string;
    written := false;

    while true {
        message := compiler_wait_for_message();

        if message.kind == {
            case .TYPECHECKED;
                checked := cast(*Message_Typechecked) message;
                for checked.procedure_headers {
                    header := it.expression;
                    for header.notes if it.text == "command" array_add(*commands, copy_string(header.name));
                }

            case .PHASE;
                phase := cast(*Message_Phase) message;
                if phase.phase == .TYPECHECKED_ALL_WE_CAN && !written {
                    written = true;
                    add_build_string(command_list(commands), w);
                }

            case .COMPLETE;
                break;
        }
    }

    compiler_end_intercept(w);
}

// `COMMANDS :: Command.[ .{ "greet", greet }, ... ];` for the names found.
command_list :: (names: [] string) -> string {
    builder: String_Builder;

    append(*builder, "COMMANDS :: Command.[\n");
    for names print_to_builder(*builder, "    .{ \"%\", % },\n", it, it);

    append(*builder, "];\n");

    return builder_to_string(*builder);
}

#run build();
```

The project's `jacket.toml` names `build.jai` as its entry, so `jacket run` builds through it:

```console cwd=../examples/metaprograms/commands
$ jacket run
   Toolchain jaic 0.42.0, debug profile, aarch64-apple-darwin
   Compiling commands (build.jai)
     Backend cranelift 0.134.4
    Finished debug [unoptimized] in 0.20s
     Running `commands`
greet: hello
count: 1 2 3 
```

Add a third procedure with `@command` and it shows up in the list with no other change. The same loop can check rules a project cares about, such as "every exported procedure has a doc comment", and stop the build with `compiler_report` when one is broken.

## Plugins

A metaprogram written for one project can't be reused easily. A plugin is a module that hooks into a build the same way, written once and switched on from the command line. `jaic main.jai +Name` compiles `main.jai` with the plugin `Name` intercepting it, with no `build.jai` at all. The boards in [Other targets](other-targets.md) are plugins: `--target Mps2_An386` adds `+Extensions/Embedded/Boards/Mps2_An386`, which sets the CPU, the linker script and the start-up code.

[Workspaces and plugins](../metaprogramming/workspaces.md) describes every message, the plugin hooks and how options reach a plugin, and the [Compiler module](../metaprogramming/compiler-module.md) describes the checked syntax tree that messages carry.

The executable `commands` above landed in the project folder, not under `target/out/` with the profile's name, because the metaprogram chose its own name and place. [Build programs](build-programs.md) shows how a metaprogram keeps the profile's settings and Jacket's output folder.
