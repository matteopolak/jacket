// A build plugin that links Linux x86-64 executables from a Windows host. Enable it with `+linux_build`.
//
// It sets the target to Linux with the X64 backend and a custom link step that runs `ld.lld.exe` from a Linux
// cross toolchain. The toolchain root is the `LINUX_MULTIARCH_ROOT` environment variable, or
// `C:/UnrealToolchains/v21_clang-15.0.1-centos7` when it is empty. The module does not compile on other hosts.

// Allocates the plugin and returns it, or null if allocation fails. It sets `before_intercept`, `add_source`,
// `message`, `finish` and `shutdown`, and no `init`.
get_plugin :: Impl.get_plugin;
// Sets the plugin's workspace to the Linux target with the X64 backend and a custom link command. Leaves
// `flags` unchanged.
before_intercept :: Impl.before_intercept;
// Does nothing.
add_source :: Impl.add_source;
// Prints the executable name at `PRE_WRITE_EXECUTABLE`. At `READY_FOR_CUSTOM_LINK_COMMAND` it links the
// executable at `<output_path>/<output_executable_name>` with the toolchain's linker and signals that the
// custom link is complete.
//
// If the linker fails or times out, logs the error, records the exit code in the message and marks the
// workspace failed.
message :: Impl.message;
// Does nothing.
finish :: Impl.finish;
// Frees the plugin.
shutdown :: Impl.shutdown;

#scope_file
WINDOWS_HOST :: #run,host -> bool {
    return OS == .WINDOWS;
};

#assert WINDOWS_HOST;

Impl :: #import "internal/build/linux-link";
