// A build plugin that runs the executable a workspace produced once its build succeeds. Enable it with
// `+Autorun`; the options after it are passed to the program as its arguments.
//
// [get_plugin] returns the plugin. [run_build_result_of_workspace] and [run_native] start a program directly.
// Failures to start the program, and nonzero exits, are logged as errors rather than failing the build.

#assert OS == .MACOS || OS == .LINUX || OS == .WINDOWS, "Autorun requires a native Process backend";

#load "../internal/build/autorun.jai";
