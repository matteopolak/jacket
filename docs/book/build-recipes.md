# Build recipes

Build programs are short once you know which procedure to call. Each recipe here does one common job in a `build.jai`, and each one is a project in `docs/examples/build-recipes/` that builds as written. They use the procedures of [Extensions/Build_Profile](../extensions/build-profile.md), which [Build programs](build-programs.md) introduces.

Every recipe sits in a project whose `jacket.toml` names the build file as its entry:

```toml
[project]
entry = ["build.jai"]
```

The recipes share one shape. The build program turns its own output off, takes the options that `--release` or `--profile` chose, sets what it wants on top and hands them to `build_program`, which compiles the files in a workspace of their own. Fields set after `apply_build_profile` win over the profile, and a relative path in `build_program` starts from the folder of the `build.jai` that calls it.

## Building debug and release with a chosen name and folder

`apply_build_profile` carries the profile into the program, and the two fields after it say where the executable goes.

```jai fragment program=../examples/build-recipes/output/build.jai
#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{ do_output = false });

    options := get_build_options();
    // `--release` or `--profile NAME` arrive here; the lines after this one win.
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "hello";
    options.output_path = "bin";

    build_program(.["main.jai"], options);
}
```

```console cwd=../examples/build-recipes/output
$ jacket run
❯ output  aarch64-apple-darwin · jaic 0.47.0
  build.jai                 22 ms   39%  build script
    compile                8.5 ms   15%
    run                     14 ms   24%
  Program                   35 ms   61%
    parse                  0.6 ms    1%
    type check             5.8 ms   10%
    compile-time code      5.3 ms    9%
    codegen                5.1 ms    9%  cranelift 0.134.4 · 10 threads
    link                    18 ms   32%  ld 27106.1 (Apple)
  output                 bin/hello
✓ built debug [unoptimized] in 0.06 s
  running    bin/hello
hello
```

`jacket run --release` builds the same program optimized and without runtime checks, into the same `bin/hello`.

Leave out `output_path` and the program goes to `target/out/<platform>/<profile>/` like any other build ([The output folder](../tools/output-folder.md)).

## Writing different code for each operating system

`OS` is a constant, so `#if` keeps one branch and drops the others before they are checked.

```jai
#import "Basic";

#if OS == .WINDOWS {
    CONFIG_FOLDER :: "%APPDATA%/demo";
} else #if OS == .MACOS {
    CONFIG_FOLDER :: "~/Library/Application Support/demo";
} else {
    CONFIG_FOLDER :: "~/.config/demo";
}

main :: () {
    print("settings live in %\n", CONFIG_FOLDER);
}
```

The same test works in a build program, where `OS` is the system the build runs on. The options' `os_target` is the system the program is for ([cross-compiling](#cross-compiling-to-another-target)).

## Setting the Windows application icon

`set_icon_by_filename` writes an `.ico` file into the finished executable.

```jai fragment program=../examples/build-recipes/windows-icon/build.jai
#import "Compiler";
#import "Extensions/Build_Profile";

// The module exports nothing on other systems.
#if OS == .WINDOWS #import "Windows_Resources";

#run {
    set_build_options_dc(.{ do_output = false });

    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "hello";
    options.output_path = "bin";

    if !build_program(.["main.jai"], options) return;

    #if OS == .WINDOWS {
        set_icon_by_filename(output_file(options), "app.ico");
    }
}
```

The `#if` keeps the import and the call out of builds on other systems, where the module exports nothing. `output_file` adds the `.exe`. `add_manifest_to_executable` embeds a manifest the same way, and `disable_runtime_console` builds a program that opens no console window.

## Packing a macOS app bundle with a signature and a disk image

`MacOS_Bundler` writes the `.app` folder and `Info.plist`, then signs it and packs it.

```jai fragment program=../examples/build-recipes/macos-bundle/build.jai
#import "Compiler";
#import "Extensions/Build_Profile";
#import "MacOS_Bundler";

#run {
    set_build_options_dc(.{ do_output = false });

    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "hello";
    options.output_path = "bin";

    if !build_program(.["main.jai"], options) return;

    // The bundle procedures run macOS tools, so they are guarded.
    #if OS == .MACOS {
        plist_start("com.example.hello", "hello", "1.0.0");
        plist_write_key_value("LSMinimumSystemVersion", "13.0");
        plist_end();

        bundle := create_app_bundle("bin/Hello", output_file(options));
        codesign(bundle, "-"); // "-" signs ad hoc; name a Developer ID to distribute
        create_dmg("Hello", bundle); // writes Hello.dmg in the project folder
    }
}
```

The bundle is `bin/Hello.app`. `create_app_bundle` also takes an icon and a resource folder, which it copies into `Contents/Resources`. Nothing is notarized.

## Copying assets next to the executable

`copy_next_to_output` copies a file or a whole folder into the output folder, creating the folders on the way.

```jai fragment program=../examples/build-recipes/assets/build.jai
#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{ do_output = false });

    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "hello";
    options.output_path = "bin";

    if !build_program(.["main.jai"], options) return;

    // Copies the folder to bin/assets. Use `into` to pick a subfolder of the output.
    copy_next_to_output(options, "assets");
}
```

A missing source is reported as an error of the build.

## Linking a native library and adding linker arguments

`add_linker_arguments` appends to the arguments the linker is given, each as written.

```jai fragment program=../examples/build-recipes/native-library/build.jai
#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{ do_output = false });

    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "hello";

    // `-L/opt/zlib/lib` would add a folder to search for the library.
    add_linker_arguments(*options, "-lz");

    build_program(.["main.jai"], options);
}
```

The program declares what it calls from the library, and the link resolves it:

```jai fragment program=../examples/build-recipes/native-library/main.jai
#import "Basic";

// Resolved by the `-lz` the build adds.
zlibVersion :: () -> *u8 #foreign;

main :: () {
    print("zlib %\n", to_string(zlibVersion()));
}
```

A library that ships with the program can instead be named in the source with `#library` ([Foreign procedures and C calls](../spec/foreign/foreign.md)).

## Stripping symbols

`strip_symbols` leaves the debug information and the symbol table out of the linked program.

```jai fragment program=../examples/build-recipes/strip/build.jai
#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{ do_output = false });

    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "hello";
    strip_symbols(*options);

    build_program(.["main.jai"], options);
}
```

To strip every release build without a build program, set `strip = true` in `[profile.release]` ([Build profiles](../tools/build-profiles.md#keys)); `apply_build_profile` then calls `strip_symbols` itself.

## Adding generated code to the program

`add_build_string` gives a workspace source text, which the compiler checks like a file. The program names what it expects with `#placeholder`.

```jai fragment program=../examples/build-recipes/generated/main.jai
#import "Basic";

// Both come from build.jai.
#placeholder SQUARES;
#placeholder GREETING;

main :: () {
    print("%\n", GREETING);
    print("squares: %\n", SQUARES);
}
```

The build program makes the workspace itself, so it can add the string before the build starts:

```jai fragment program=../examples/build-recipes/generated/build.jai
#import "Basic";
#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{ do_output = false });

    w := compiler_create_workspace("hello");
    options := get_build_options(w);
    apply_build_profile(*options);
    options.output_executable_name = "hello";
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file("main.jai", w);

    // Source text added to the program, as if it were written in main.jai.
    builder: String_Builder;
    append(*builder, "SQUARES :: int.[");
    for 1..6 print(*builder, "%, ", it * it);
    append(*builder, "];\n");
    print(*builder, "GREETING :: \"%\";\n", "hello from build.jai");
    add_build_string(builder_to_string(*builder,, temp), w);

    wait_for_build(w);
}
```

```console cwd=../examples/build-recipes/generated
$ jacket run
❯ generated  aarch64-apple-darwin · jaic 0.47.0
  build.jai                 22 ms   39%  build script
    compile                8.7 ms   15%
    run                     14 ms   24%
  hello                     35 ms   61%
    parse                  0.5 ms    1%
    type check             5.8 ms   10%
    compile-time code      5.3 ms    9%
    codegen                4.8 ms    8%  cranelift 0.134.4 · 10 threads
    link                    18 ms   32%  ld 27106.1 (Apple)
  output                 target/out/host/debug/hello
✓ built debug [unoptimized] in 0.06 s
  running    target/out/host/debug/hello
hello from build.jai
squares: [1, 4, 9, 16, 25, 36]
```

[Build programs](build-programs.md) adds code in response to what the compiler found, with a message loop.

## Passing arguments to the build

Words after a lone `-` go to the build program, which reads them from `compile_time_command_line`.

```jai fragment program=../examples/build-recipes/arguments/build.jai
#import "Basic";
#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{ do_output = false });

    // Words after a lone `-` on the command line.
    arguments := get_build_options().compile_time_command_line;
    greeting := "hello";
    if arguments.count > 0 greeting = arguments[0];

    w := compiler_create_workspace("hello");
    options := get_build_options(w);
    apply_build_profile(*options);
    options.output_executable_name = "hello";
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file("main.jai", w);
    add_build_string(tprint("GREETING :: \"%\";\n", greeting), w);
    wait_for_build(w);
}
```

```console cwd=../examples/build-recipes/arguments
$ jacket run - goodbye
❯ arguments  aarch64-apple-darwin · jaic 0.47.0
  build.jai                 22 ms   39%  build script
    compile                8.6 ms   15%
    run                     14 ms   24%
  hello                     35 ms   61%
    parse                  0.7 ms    1%
    type check             6.1 ms   11%
    compile-time code      5.2 ms    9%
    codegen                5.0 ms    9%  cranelift 0.134.4 · 10 threads
    link                    18 ms   32%  ld 27106.1 (Apple)
  output                 target/out/host/debug/hello
✓ built debug [unoptimized] in 0.06 s
  running    target/out/host/debug/hello
goodbye
```

Arguments after `--` go to the program instead.

## Cross-compiling to another target

`os_target` and `cpu_target` say what the program is for, and the build program itself still runs on the host.

```jai fragment program=../examples/build-recipes/cross/build.jai
#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{ do_output = false });

    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "hello";
    options.output_path = "bin";

    // A Linux program for 64-bit ARM, built from any host.
    options.os_target = .LINUX;
    options.cpu_target = .ARM64;

    build_program(.["main.jai"], options);
}
```

```console cwd=../examples/build-recipes/cross cache
$ jacket build
❯ cross  aarch64-apple-darwin · jaic 0.47.0
  sysroot                ~/Library/Caches/jacket/toolchains/aarch64-unknown-linux-gnu/sysroot (jacket toolchain)
  build.jai                 25 ms    9%  build script
    compile                7.8 ms    3%
    run                     18 ms    7%
  Program                  246 ms   91%
    parse                  1.3 ms   <1%
    type check             6.0 ms    2%
    compile-time code      5.2 ms    2%
    codegen                4.1 ms    2%  cranelift 0.134.4 · 10 threads
    link                   229 ms   85%  lld 23.1.7 via cc 21.0.0
  output                 bin/hello
✓ built debug [unoptimized] in 0.27 s
```

The program can't run here, so use `jacket build`. Linking for another system needs that system's linker and C library; [Toolchains](other-targets.md#toolchains) says how Jacket finds them. For targets with a name, such as `wasm32-wasi` and the boards, `jacket build --target NAME` sets everything at once ([Other targets](other-targets.md)).

## Building several programs from one file

Call `build_program` once for each program. The options are a value, so change the name between the calls.

```jai fragment program=../examples/build-recipes/several/build.jai
#import "Compiler";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{ do_output = false });

    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_path = "bin";

    options.output_executable_name = "server";
    if !build_program(.["server/main.jai"], options, name = "server") return;

    options.output_executable_name = "client";
    build_program(.["client/main.jai"], options, name = "client");
}
```

```console cwd=../examples/build-recipes/several
$ jacket build
❯ several  aarch64-apple-darwin · jaic 0.47.0
  build.jai                 24 ms   27%  build script
    compile                7.7 ms    9%
    run                     16 ms   19%
  server                    34 ms   39%
    parse                  0.6 ms    1%
    type check             5.7 ms    6%
    compile-time code      5.2 ms    6%
    codegen                4.9 ms    6%  cranelift 0.134.4 · 10 threads
    link                    18 ms   20%  ld 27106.1 (Apple)
  client                    30 ms   34%
    parse                  0.7 ms    1%
    type check             2.2 ms    2%
    compile-time code      5.8 ms    7%
    codegen                4.3 ms    5%  cranelift 0.134.4 · 10 threads
      lower                1.3 ms    2%
      emit                 2.9 ms    3%
      unit                 0.1 ms   <1%
    link                    17 ms   19%  ld 27106.1 (Apple)
  output                 bin/server
  output                 bin/client
✓ built debug [unoptimized] in 0.09 s
```

`jacket run` runs the program built last, here `bin/client`.

## Running the tests before a build

A build program can run `jacket test` and stop the build when it fails. `compiler_report` ends the build with a message.

```jai fragment program=../examples/build-recipes/tests/build.jai
#import "Basic";
#import "Compiler";
#import "Process";
#import "Extensions/Build_Profile";

#run {
    set_build_options_dc(.{ do_output = false });

    // Run the project's tests first; a failure stops the build.
    started, exit_code, output, errors := os_run_command("jacket", "test", capture_and_return_output = true);
    if !started || exit_code != 0 {
        compiler_report(tprint("tests failed:\n%%", output, errors));
        return;
    }

    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "hello";

    build_program(.["main.jai"], options);
}
```

```console cwd=../examples/build-recipes/tests
$ jacket build
❯ tests  aarch64-apple-darwin · jaic 0.47.0
  build.jai                6.45 s   99%  build script
    compile                9.2 ms   <1%
    run                     17 ms   <1%
    programs run           6.42 s   99%  jacket (6.42 s)
  Program                   36 ms    1%
    parse                  0.8 ms   <1%
    type check             6.0 ms   <1%
    compile-time code      5.4 ms   <1%
    codegen                5.1 ms   <1%  cranelift 0.134.4 · 10 threads
    link                    19 ms   <1%  ld 27106.1 (Apple)
  output                 target/out/host/debug/hello
✓ built debug [unoptimized] in 6.49 s
```

The tests are in `tests/add.jai`, which loads `main.jai` ([Testing](testing.md)).
