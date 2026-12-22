# Metaprograms

`jacket new` has been giving us a `build.jai` since [the first chapter](getting-started.md), and we've left it alone. It's a Jai program that runs at compile time and compiles your program:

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

A workspace is a separate compilation, with its own files, options and result. The script turns off output for the workspace it's running in, creates another for the program, configures it through an ordinary struct and adds the source file. A program that drives the compiler like this is called a metaprogram, and it can do much more than choose options, because the compiler will also tell it what it finds along the way.

## Letting the build write the table

The calculator's builtin functions are still listed by hand: once as procedures and once in `FUNCTION_NAMES`. It would be nicer to mark a procedure as a builtin where it's written and have the table follow. In the module, the list and the code that expanded it are replaced by a promise that `FUNCTIONS` will exist, and each builtin gets a note:

```jai fragment program=../examples/metaprograms/calc/modules/Calc/evaluate.jai
// The build program writes this table from the procedures marked @builtin.
#placeholder FUNCTIONS;

builtin_max :: (args: [] float64) -> float64 {
    best := args[0];
    for args if it > best best = it;
    return best;
} @builtin
```

`#placeholder` lets code that mentions `FUNCTIONS` compile as far as it can while the name is still missing. Somebody then has to supply it, which is the build program's job.

## Listening to the compiler

Between `compiler_begin_intercept` and `compiler_end_intercept`, the compiler sends the metaprogram a message for each thing that happens in the workspace, and `compiler_wait_for_message` receives them one at a time:

```jai fragment program=../examples/metaprograms/calc/build.jai
    compiler_begin_intercept(w);
    add_build_file("main.jai", w);

    builtins: [..] string;
    calc_import: *Message;
    written := false;

    while true {
        message := compiler_wait_for_message();
```

We care about four kinds. An `.IMPORT` message says a module has been brought in, and we keep the one for `Calc`. A `.TYPECHECKED` message carries declarations that have just passed type checking, and among their procedure headers we pick out the ones with our note:

```jai fragment program=../examples/metaprograms/calc/build.jai
            case .TYPECHECKED;
                checked := cast(*Message_Typechecked) message;
                for checked.procedure_headers {
                    header := it.expression;
                    for header.notes {
                        if it.text != "builtin" continue;
```

A `.PHASE` message marks a stage of the build. Once the compiler has type checked everything it can without the missing table, we write the table as a string and add it to the workspace. Passing the saved import message puts the declaration inside `Calc`, where the builtins are visible:

```jai fragment program=../examples/metaprograms/calc/build.jai
            case .PHASE;
                phase := cast(*Message_Phase) message;
                if phase.phase == .TYPECHECKED_ALL_WE_CAN && !written {
                    written = true;
                    add_build_string(function_table(builtins), w, calc_import);
                }
```

The fourth is `.COMPLETE`, which ends the loop. `function_table` is the generator from [the compile-time chapter](compile-time.md), moved into `build.jai` and taking its names from what was found.

```console cwd=../examples/metaprograms/calc
$ jacket run
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  build.jai                 26 ms   34%  build script
    compile                9.3 ms   12%
    run                     17 ms   22%
  calc                      52 ms   66%
    parse                  0.9 ms    1%
    type check              15 ms   19%
    compile-time code      9.1 ms   12%
    codegen                8.4 ms   11%  cranelift 0.134.4 · 10 threads
    link                    19 ms   24%  ld 27106.1 (Apple)
  output                 calc
✓ built debug [unoptimized] in 0.08 s
  running    calc
$1 = 14
$2 = 2.5
$3 = 11.5
$4 = 35
  2 * (3 +
          ^ expected a number
  depth + 1
  ^^^^^ unknown name
((14 + 2.5) / 3)
  14 + 2.5 -> 16.5
  16.5 / 3 -> 5.5
= 5.5
history, newest first:
  $4 = 35
  $3 = 11.5
  $2 = 2.5
  $1 = 14
```

The output is the same as it has been, `#assert` checks and all, but a new builtin is now one procedure with a note after it.

## Enforcing your own rules

Since the metaprogram sees every declaration, it can hold the code to conventions the language knows nothing about. The table relies on each builtin's name starting with `builtin_`, so the build checks that and reports a mistake at the declaration, the same way the compiler reports its own errors:

```jai fragment program=../examples/metaprograms/calc/build.jai
                        _, has_prefix := calc_name(header.name);
                        if !has_prefix {
                            compiler_report(tprint("`%` is marked @builtin, so its name must start with `%`", header.name, PREFIX), make_location(header));
                        }
```

Here is a program that breaks the rule, built by the same script:

```jai fragment program=../examples/metaprograms/misnamed/calc/main.jai
double :: (args: [] float64) -> float64 {
    return args[0] * 2;
} @builtin
```

```console cwd=../examples/metaprograms/misnamed/calc fails
$ jacket run
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  build.jai                 18 ms  100%  build script
    compile                 11 ms   59%
    run                    7.6 ms   41%
× failed in front end after 0.03 s  1 error

error[metaprogram-report]: `double` is marked @builtin, so its name must start with `builtin_`
   ╭─[main.jai:3:1]
 2 │
 3 │ double :: (args: [] float64) -> float64 {
   · ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
 4 │     return args[0] * 2;
   ╰─
   ╭─[build.jai:35:29]
34 │                         if !has_prefix {
35 │ …        compiler_report(tprint("`%` is marked @builtin, so its name must start with `%`", header.name, PREFIX), make_location(header));
   ·          ────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────── reported by the metaprogram here
36 │                         }
   ┆
76 │
77 │ #run build();
   · ──────────── while running compile-time code started here
   ╰─
```

A team might use the same loop to reject a banned procedure, to require a note on anything exported, or to collect every test and generate the `main` that runs them.

A check or generator that's useful in more than one project can be packaged as a [plugin](../spec/compile-time/plugins.md), which a build program loads and passes the messages to. The full set of messages is in the reference under [messages](../spec/compile-time/messages.md).
