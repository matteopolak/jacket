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

## Random bytes

```jai,skip_on(wasm)
key: [16] u8;
assert(random_bytes(key));
```

`random_bytes(out)` fills a buffer from the system's secure random generator (`getentropy`, or `BCryptGenRandom` on Windows) and returns `false` when the system could not give the bytes; the buffer is then not to be used. Use it for tokens, keys and salts. It does not exist on wasm.

## The machine

`host_name()` and `user_name()` give the machine and the user, in temporary storage; `""` when the system will not say. `process_id()` is the number the system gave the running program.
For the processor count use `Extensions/Io`'s `processor_count`.

`run`, `host_name`, `user_name` and `process_id` do not exist on wasm. The environment functions do.

## Replaces

`Environment`, which is deleted. The doc-test harness (`crates/jacket/src/test/shared.rs`) uses `System`.
