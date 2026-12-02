# Minimal_Metaprogram

## Public declaration inventory

- `is_absolute_path :: (path: string) -> bool`
- `build :: ()`

## Public type members

No public aggregate fields or enum members were identified.

## Behavioral contract and constraints

`build()` creates a workspace named `Target Program`; if workspace creation fails, it prints a message and returns. It reads `options.compile_time_command_line`, skips empty strings, and treats every nonempty argument beginning with `-` as an option. It recognizes `-no_cwd`, `-release`, `-x64`, and `-llvm`; other dash-prefixed strings are ignored. Every non-option string is added as a source file, preserving argument order. It does not intercept compiler messages or return a status.

`-release` calls `set_optimization(*options, .OPTIMIZED)`, disables stack traces, and commits the changed build options. This selects the `.OPTIMIZED` tier, not `.VERY_OPTIMIZED`. `-no_cwd` disables the initial working-directory change. `-x64` and `-llvm` assign a local backend selection but do not themselves mark options modified; absent another option/output-path change that triggers `set_build_options`, these choices are not committed. The default backend/optimization settings therefore otherwise come from the workspace options.

The first source argument sets the output name and, when it has a directory part, the output location. That directory part is made absolute relative to the original working directory using a simple absolute-path heuristic; the basename becomes `output_executable_name`. If the source has no directory part, the original working directory is used as the source working directory. Unless `-no_cwd` is set, the process working directory is changed to that directory, and each relative source argument is rewritten relative to the original working directory before being added to the workspace, so relative paths resolve from the first source's directory. The module adds no import search or path resolution of its own. With `-no_cwd`, relative source strings and the process working directory are left unchanged; a relative source is then resolved against the directory containing the `add_build_file` call rather than the metaprogram's process working directory. The working directory is not restored by `build()`. All collected source paths are added through `add_build_file`.

`is_absolute_path` is a deliberately limited string heuristic: empty strings are false; a leading `/` or `\\` is true; and a string of at least three bytes with `:` at index 1 is true on every target. A two-byte drive prefix alone is not accepted. It does not normalize or validate a path, and no filesystem existence or import-resolution guarantee is added.