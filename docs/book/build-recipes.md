# Build recipes

Most build programs do one or two ordinary things, and it's quicker to copy them than to work them out from the module reference. This chapter collects the common ones, using [Extensions/Build_Profile](../extensions/build-profile.md) as [Build programs](build-programs.md) did. Each project here names `build.jai` as its entry in `jacket.toml`.

## The outline

Every recipe starts from the same few lines. The build program turns off its own output, fetches the options that `--release` or `--profile` chose, changes what it needs to and compiles the program with them. This one gives the executable a name and a folder:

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
❯ output  aarch64-apple-darwin · jaic 0.48.1
  build.jai                 74 ms   51%  build script
    compile                 52 ms   36%
    run                     22 ms   15%
  Program                   71 ms   49%
    parse                  1.3 ms    1%
    type check              11 ms    7%
    compile-time code      9.1 ms    6%
    codegen                 23 ms   16%  direct · 10 threads
    link                    27 ms   18%  ld 27106.1 (Apple)
  output                 bin/hello
✓ built debug [unoptimized] in 0.15 s
  running    bin/hello
hello
```

Paths given to `build_program` are relative to the folder of the file that calls it. Without an `output_path`, the program lands under `target/out/` as usual.

## Several programs

Since the options are an ordinary value, you can change them between calls:

```jai fragment program=../examples/build-recipes/several/build.jai
    options.output_executable_name = "server";
    if !build_program(.["server/main.jai"], options, name = "server") return;

    options.output_executable_name = "client";
    build_program(.["client/main.jai"], options, name = "client");
```

With several programs, `jacket run` asks which one: `jacket run --bin server`.

## Copying files next to the program

Data that the program reads at run time has to end up beside it. `copy_next_to_output` takes a file or a whole folder:

```jai fragment program=../examples/build-recipes/assets/build.jai
    if !build_program(.["main.jai"], options) return;

    // Copies the folder to bin/assets. Use `into` to pick a subfolder of the output.
    copy_next_to_output(options, "assets");
```

## Running the tests first

A build program can run other programs, `jacket test` included, and `compiler_report` stops the build with a message of your choosing:

```jai fragment program=../examples/build-recipes/tests/build.jai
    // Run the project's tests first; a failure stops the build.
    started, exit_code, output, errors := os_run_command("jacket", "test", capture_and_return_output = true);
    if !started || exit_code != 0 {
        compiler_report(tprint("tests failed:\n%%", output, errors));
        return;
    }
```

`os_run_command` comes from the `Process` module.

## Generating code

`add_build_string` adds source text to the program, which is compiled as if it had been in a file. Here the program declares what it expects to be given with `#placeholder`:

```jai fragment program=../examples/build-recipes/generated/main.jai
// Both come from build.jai.
#placeholder SQUARES;
#placeholder GREETING;
```

This has to happen before compilation starts, so the build program creates the workspace itself instead of calling `build_program`:

```jai fragment program=../examples/build-recipes/generated/build.jai
    // Source text added to the program, as if it were written in main.jai.
    builder: String_Builder;
    append(*builder, "SQUARES :: int.[");
    for 1..6 print(*builder, "%, ", it * it);
    append(*builder, "];\n");
    print(*builder, "GREETING :: \"%\";\n", "hello from build.jai");
    add_build_string(builder_to_string(*builder,, temp), w);
```

```console cwd=../examples/build-recipes/generated
$ jacket run
❯ generated  aarch64-apple-darwin · jaic 0.48.1
  build.jai                 30 ms   22%  build script
    compile                 12 ms    9%
    run                     18 ms   14%
  hello                    104 ms   78%
    parse                  1.2 ms    1%
    type check             8.7 ms    7%
    compile-time code      8.8 ms    7%
    codegen                 55 ms   41%  direct · 10 threads
    link                    31 ms   23%  ld 27106.1 (Apple)
  output                 target/out/host/debug/hello
✓ built debug [unoptimized] in 0.14 s
  running    target/out/host/debug/hello
hello from build.jai
squares: [1, 4, 9, 16, 25, 36]
```

[Build programs](build-programs.md) generates code in response to what's being compiled, with a message loop.

## Arguments to the build

Words after a lone `-` go to the build program, and words after `--` go to the program it builds. The build reads its own from the options:

```jai fragment program=../examples/build-recipes/arguments/build.jai
    // Words after a lone `-` on the command line.
    arguments := get_build_options().compile_time_command_line;
    greeting := "hello";
    if arguments.count > 0 greeting = arguments[0];
```

```console cwd=../examples/build-recipes/arguments
$ jacket run - goodbye
❯ arguments  aarch64-apple-darwin · jaic 0.48.1
  build.jai                 34 ms   27%  build script
    compile                 13 ms   11%
    run                     21 ms   17%
  hello                     89 ms   73%
    parse                  1.1 ms    1%
    type check             7.6 ms    6%
    compile-time code      9.4 ms    8%
    codegen                 42 ms   34%  direct · 10 threads
    link                    29 ms   24%  ld 27106.1 (Apple)
  output                 target/out/host/debug/hello
✓ built debug [unoptimized] in 0.13 s
  running    target/out/host/debug/hello
goodbye
```

## Linking a system library

A foreign procedure with no `#library` needs the link told where to find it:

```jai fragment program=../examples/build-recipes/native-library/main.jai
// Resolved by the `-lz` the build adds.
zlibVersion :: () -> *u8 #foreign;
```

```jai fragment program=../examples/build-recipes/native-library/build.jai
    // `-L/opt/zlib/lib` would add a folder to search for the library.
    add_linker_arguments(*options, "-lz");
```

A library that ships with your project is better named in the source, as [Foreign procedures](../spec/foreign/foreign.md) describes, and then no build program is needed.

## Shipping on Windows and macOS

To give a Windows executable an icon, set it once the file exists:

```jai fragment program=../examples/build-recipes/windows-icon/build.jai
    #if OS == .WINDOWS {
        if options.os_target == .WINDOWS set_icon_by_filename(output_file(options), "app.ico");
    }
```

`set_icon_by_filename` comes from `Windows_Resources`, which exports nothing elsewhere, so the import is inside `#if OS == .WINDOWS` as well. The same module can embed a manifest or build a program that opens no console window.

On macOS, `MacOS_Bundler` writes the `.app` folder and its `Info.plist`, then signs it and packs a disk image:

```jai fragment program=../examples/build-recipes/macos-bundle/build.jai
        if options.os_target == .MACOS {
            plist_start("com.example.hello", "hello", "1.0.0");
            plist_write_key_value("LSMinimumSystemVersion", "13.0");
            plist_end();

            bundle := create_app_bundle("bin/Hello", output_file(options));
            codesign(bundle, "-"); // "-" signs ad hoc; name a Developer ID to distribute
            create_dmg("Hello", bundle); // writes Hello.dmg in the project folder
        }
```

Notarizing it with Apple is left to you.

## Another operating system

Setting `os_target` and `cpu_target` cross-compiles, while the build program itself keeps running on your machine. A build program that does more than that, such as reading files or running tools, is better written as a `#run,host`. A plain `#run` describes the target, so in a cross build it can use only what your machine can [answer for that target](other-targets.md#compile-time-code-in-a-cross-build), and paths take the target's form. In a `#run,host`, `OS` is your machine's, so the program's system is the one in `options.os_target`.

Passing `-os` to the build itself changes this, because the build program then describes the named system too. `jacket build --target web` and `jacket build --target android` pass it, and [Android apps](../extensions/android-app.md) covers the second.

The options name the program's target:

```jai fragment program=../examples/build-recipes/cross/build.jai
    // A Linux program for 64-bit ARM, built from any host.
    options.os_target = .LINUX;
    options.cpu_target = .ARM64;
```

```console cwd=../examples/build-recipes/cross cache
$ jacket build
❯ cross  aarch64-apple-darwin · jaic 0.48.1
  sysroot                ~/Library/Caches/jacket/toolchains/aarch64-unknown-linux-gnu/sysroot (jacket toolchain)
  build.jai                 36 ms    7%  build script
    compile                 14 ms    3%
    run                     22 ms    4%
  Program                  474 ms   93%
    parse                  1.0 ms   <1%
    type check             6.9 ms    1%
    compile-time code      9.1 ms    2%
    codegen                7.9 ms    2%  direct · 10 threads
    link                   449 ms   88%  lld 23.1.7 via cc 21.0.0
  output                 bin/hello
✓ built debug [unoptimized] in 0.51 s
```

Linking for another system needs its linker and C library, which [Toolchains](other-targets.md#toolchains) explains how to get.

Two jobs need no build program at all. Stripping symbols is `strip = true` in a [profile](../tools/build-profiles.md#keys), and building for WebAssembly or a board is `jacket build --target`, the subject of [Other targets](other-targets.md).
