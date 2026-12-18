# System

`Extensions/System` covers the program's surroundings: its environment variables, other programs it starts, and the machine it
runs on. It is imported by path, so it can share a name with the public `System` module.

```jai
#import "Extensions/System";
```

## Environment variables

- `environment_variable(name)` is the value, or `""` when unset. It lives in temporary storage.
- `has_environment_variable(name)` tells an empty value from an unset one.
- `output_directory()`, `output_path(relative)` and `resolve_output_directory(over)` find where the repository's tools keep
  generated test and benchmark data (`JACKET_OUTPUT_DIR`, else `target`).

Values are UTF-8 on every platform. The module only reads variables.

## Running a program

```jai,only(linux, macos)
result := run("/bin/sh", "-c", "printf hello; exit 3", timeout_ms = 5000);
defer free_run(*result);
// result.status == .EXITED, result.code == 3, result.out == "hello"
```

`run` always captures the output, closes the program's input, and never uses a shell. `status` says how it ended:
`EXITED` (see `code`), `SIGNALED` (see `signal`, Unix only), `TIMED_OUT` or `NOT_STARTED`. `succeeded(result)` is
"exited with 0". One `free_run` releases both output strings, and it is safe to call twice.

For a program you want to feed input or read while it runs, use `create_process` from the public `Process` module.

## Becoming another program

`replace_process(..args)` runs a program in place of this one: same process id, environment, working directory and
standard streams, so a terminal waiting for this program waits for the new one. The engine's editor uses it to restart
into an executable it has just rebuilt. It returns false only when the program could not be started (and always on
Windows), and this program then goes on. Files opened without close-on-exec stay open in the new program.

```jai,no_run
if !replace_process("./editor", "--restore", "state.json") print("could not restart\n");
```

## Random bytes

```jai,skip_on(wasm)
key: [16] u8;
assert(random_bytes(key));
```

`random_bytes(out)` fills a buffer from the system's secure random generator (`getentropy`, or `BCryptGenRandom` on Windows) and returns `false` when the system could not give the bytes; the buffer is then not to be used. Use it for tokens, keys and salts. It does not exist on wasm.

## The machine

`host_name()` and `user_name()` give the machine and the user, in temporary storage; `""` when the system will not say. `process_id()` is the number the system gave the running program.
For the processor count use `Extensions/Io`'s `processor_count`.

`run`, `replace_process`, `host_name`, `user_name` and `process_id` do not exist on wasm or with no operating system. The environment functions do.

## Shared libraries

`open_library(path)` loads a shared library and returns a `Shared_Library` with a `Library_Error`; `find_symbol(library, name)` gives the address of a procedure or variable in it; `close_library(*library)` unloads it. Linux and macOS use `dlopen`, Windows `LoadLibraryW`. Not on wasm.

```jai,skip_on(wasm)
library, error := open_library("no/such/library.so");
assert(error.kind == .NOT_FOUND);
```

The error's `message` is the system's own text (`dlerror`, `FormatMessage`) and is in temporary storage. A closed or zero-value `Shared_Library` is safe to close and finds no symbols. Each library has its own globals, so a library built from the same modules as the program has its own copy of their state: share data by passing pointers through the procedures you look up. A path that is already open gives the open library again, so a program that reloads a library should write each build to a new file name. Closing a library invalidates every address looked up from it.

## Counting instructions

`Instruction_Counter` counts the user-space instructions the thread that opened it retires: a measure of work that does
not depend on the clock or on how busy the machine is.

```jai,skip_on(wasm)
counter: Instruction_Counter;
if open_instruction_counter(*counter) {
    defer close(*counter);
    resume_counting(*counter);
    // ... the work ...
    pause_counting(*counter);
    print("% instructions\n", instructions_counted(*counter));
}
```

It opens paused. It needs Linux on x86-64 or ARM64 with a hardware counter (`perf_event_open`); elsewhere, in a virtual
machine without a virtual PMU, or when the kernel forbids it, `open_instruction_counter` returns false and `error` says
why and what to try. `Extensions/Testing` uses it for `count_instructions` in benchmarks.

## Replaces

`Environment`, which is deleted. The doc-test harness (`crates/jacket/src/test/shared.rs`) uses `System`.
