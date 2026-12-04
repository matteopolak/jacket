// A build plugin that links Linux x86-64 executables from a Windows host. Enable it with `+linux_build`.
//
// It sets the target to Linux with the X64 backend and a custom link step that runs `ld.lld.exe` from a Linux
// cross toolchain. The toolchain root is the `LINUX_MULTIARCH_ROOT` environment variable, or
// `C:/UnrealToolchains/v21_clang-15.0.1-centos7` when it is empty. The module does not compile on other hosts.

#scope_file
WINDOWS_HOST :: #run,host -> bool {
    return OS == .WINDOWS;
};

#assert WINDOWS_HOST;

#load "linux-link.jai";
