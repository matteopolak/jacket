// The metaprogram that compiles a program from command-line options and plugins. [build] runs it.
//
// The arguments name the source files, `-add` and `-run` code, and build options; [HELP_STRING] lists them. An
// argument `+Name` loads the module `Name` as a plugin through its `get_plugin` and gives it the arguments up
// to the next `+Name` or a lone `-`. A lone `-` ends plugin and option parsing; the arguments after it go to
// the program as its compile-time command line.
//
// Invalid options exit with status 1. The plugins in [plugins] receive every compiler message until the build
// completes.

// The plugins that were added to the build.
plugins: [..] *C.Metaprogram_Plugin;
// Set to print what the build does.
verbose := false;

// The help text of the default build.
HELP_STRING :: #string DONE
Default build: source.jai [options] [+Plugin plugin-options] [- target-arguments]
  -add CODE / -run CODE          add declarations or compile-time work
  -exe NAME / -output_path DIR   select the executable destination
  -import_dir DIR                prepend a module search directory
  -o / -od / -very_debug         select optimization and debugging
  -llvm / -x64                   select a compiler backend
  -no_inline -no_dce -no_split    adjust optimization passes
  -output_ir                     retain LLVM IR before and after optimization
  -quiet -no_color -msvc_format -natvis -verbose
  -debug_for -debugger -no_backtrace_on_crash
  -context_size BYTES            set the maximum context allocation
  +Check                         run the Check plugin (off unless asked for)
  -help / -? / -version          display information
DONE

// Returns whether `path` looks absolute: it starts with `/` or `\`, or is at least three bytes long with `:`
// as its second byte.
//
// A heuristic for both Unix and Windows paths. It does not check that a drive letter is valid, and the empty
// string is not absolute.
is_absolute_path :: (path: string) -> bool {
    if path.count == 0 return false;
    return path[0] == #char "/" || path[0] == #char "\\" || (path.count >= 3 && path[1] == #char ":");
}

// Runs the default build: creates the target workspace, applies the build profile (`apply_build_profile` from
// `Extensions/Build_Profile`) and then the command-line options, loads the requested plugins, adds the sources
// and processes compiler messages until the build completes.
//
// Prints help or version information and returns when `-help` or `-version` is given without sources. An
// invalid option exits with status 1; a plugin that fails to start exits with status 0 after logging.
build :: () {
    execute_default_build();
}

// Passes each compiler message to the `message` callback of every plugin until the `COMPLETE` message for `w`,
// then ends interception, calls each plugin's `finish` and shuts the plugins down.
//
// Marks `w` as failed when the completion message carries an error. If the compiler stops sending messages
// first, reports an error and shuts the plugins down without calling `finish`.
message_loop :: (w: Workspace) {
    failed := false;

    while true {
        message := C.compiler_wait_for_message();
        if !message {
            C.compiler_end_intercept(w);
            shutdown_plugins();
            C.compiler_report("Target workspace ended without a completion message.");
            return;
        }

        for p: plugins if p.message p.message(p, message);

        if message.workspace == w && message.kind == .COMPLETE {
            complete := cast(*C.Message_Complete) message;
            failed = complete.error_code != .NONE;
            break;
        }
    }

    C.compiler_end_intercept(w);
    for p: plugins if p.finish p.finish(p);

    shutdown_plugins();
    if failed C.compiler_set_workspace_status(.FAILED, w);
}

#scope_module
using #import "Basic";
C :: #import "Compiler";
S :: #import "String";
F :: #import "File";
P :: #import "Extensions/Build_Profile";
#load "../internal/build/default-options.jai";
#load "../internal/build/default-workspace.jai";
#load "../internal/build/default-plugins.jai";
