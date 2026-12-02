# Autorun

## Public declaration inventory

- `run_build_result_of_workspace :: (w: Workspace, args : [] string = .[])`
- `run_native :: (executable_path_without_extension: string, args: []string)`
- `get_plugin :: () -> *Plugin`
- `init :: (_p: *Plugin, options: [] string) -> bool`
- `message :: (_p: *Plugin, message: *Compiler.Message)`
- `shutdown :: (_p: *Plugin)`

## Behavioral contract and constraints

The plugin runs successful executable workspace builds on macOS, Linux, and Windows. It joins the output directory and executable name, preserves absolute executable names, resolves a full path, and forwards arguments to the launched program. On Windows an extensionless request first checks the exact file and then tries `.exe`. Output directories do not need a trailing separator. Non-executable outputs are logged and skipped; process-launch and nonzero-exit failures are logged as errors.

The module has no extra configuration: workspace build options select the executable, and plugin arguments become its argument array. Ordinary cross compilation does not run foreign-platform executables.
