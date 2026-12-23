# System

`Extensions/System` covers what surrounds a program: environment variables, other programs it starts and the machine it runs on. It's imported by path, so it can share a name with the public `System` module, and replaces the deleted `Environment` module.

```jai
#import "Basic";
#import "Extensions/System";

main :: () {
    result := run("/bin/sh", "-c", "printf hello; exit 3", timeout_ms = 5000);
    defer free_run(*result);
    print("% % %\n", result.status, result.code, result.out);

    print("[%] %\n", environment_variable("NOT_SET_ANYWHERE"), has_environment_variable("NOT_SET_ANYWHERE"));

    key: [16] u8;
    print("%\n", random_bytes(key));

    _, error := open_library("no/such/library.so");
    print("%\n", error.kind);
}
```

```text
EXITED 3 hello
[] false
true
NOT_FOUND
```

The program it runs is `/bin/sh`, so this one is for Unix; on Windows name `cmd` and its `/c` flag.

## Environment variables

`environment_variable(name)` is the value in temporary storage, or `""` when unset, and `has_environment_variable(name)` tells an empty value from an unset one. Values are UTF-8 on every platform and the module only reads them. `output_directory()`, `output_path(relative)` and `resolve_output_directory(over)` find where the repository's tools keep generated test and benchmark data (`JACKET_OUTPUT_DIR`, else `target`).

## Running programs

`run` always captures the output, closes the program's input and never uses a shell. `status` is `EXITED` (see `code`), `SIGNALED` (see `signal`, Unix only), `TIMED_OUT` or `NOT_STARTED`, `succeeded(result)` means exited with 0 and one `free_run`, safe to call twice, releases both output strings. To feed a program input or read it while it runs use `create_process` from the public `Process` module.

`replace_process(..args)` runs a program in place of this one, keeping the process id, environment, working directory and standard streams, so a terminal waiting for this program waits for the new one, which is how the engine's editor restarts into an executable it rebuilt. It returns false only when the program couldn't be started (and always on Windows), and this one goes on. Files opened without close-on-exec stay open.

```jai fragment
if !replace_process("./editor", "--restore", "state.json") print("could not restart\n");
```

## Random bytes and the machine

`random_bytes(out)` fills a buffer from the system's secure generator (`getentropy`, or `BCryptGenRandom` on Windows) for tokens, keys and salts, returning false when it couldn't, in which case don't use the buffer. `host_name()` and `user_name()` name the machine and user in temporary storage, `""` if the system won't say, and `process_id()` is this program's number; for the processor count use `Extensions/Io`'s `processor_count`. `run`, `replace_process`, `host_name`, `user_name` and `process_id` don't exist on wasm or with no operating system, nor `random_bytes` on wasm, while the environment functions do.

## Shared libraries

`open_library(path)` loads a shared library (`dlopen` on Linux and macOS, `LoadLibraryW` on Windows) and returns a `Shared_Library` with a `Library_Error`, whose `message` is the system's own text in temporary storage, `find_symbol(library, name)` gives a procedure's or variable's address and `close_library(*library)` unloads it, invalidating every address from it. A closed or zero library is safe to close and finds nothing. Each library has its own globals, so one built from the same modules as the program has its own copy of their state, and data should be shared through pointers passed to procedures you look up. Opening an already open path gives the open library again, so a program reloading a library should write each build to a new name. Not on wasm.

## Counting instructions

`Instruction_Counter` counts the user-space instructions the thread that opened it retires, a measure of work that doesn't depend on the clock or the machine's load:

```jai fragment
counter: Instruction_Counter;
if open_instruction_counter(*counter) {
    defer close(*counter);
    resume_counting(*counter);
    // ... the work ...
    pause_counting(*counter);
    print("% instructions\n", instructions_counted(*counter));
}
```

It opens paused and needs Linux on x86-64 or arm64 with a hardware counter (`perf_event_open`); elsewhere, in a virtual machine without a virtual PMU or where the kernel forbids it, opening returns false and `error` says why and what to try. [Testing](testing.md) uses it for `count_instructions` in benchmarks.
