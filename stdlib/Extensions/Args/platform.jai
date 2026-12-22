// Environment variables and terminal detection, the two OS facts Args needs.

#scope_module

#if OS == .WASM {
    wasi :: #system_library "wasi_snapshot_preview1"; @native(external)
    wasi_proc_exit :: (status: u32) #foreign wasi "proc_exit";
}

// Basic exposes exit on native targets. WASI commands terminate through the
// preview1 process ABI, rather than an unresolved host libc import.
terminate_process :: (status: s32) {
    #if OS == .WASM wasi_proc_exit(cast(u32) status);
    else exit(status);
}

Env :: #import "internal/environment";

#if OS == .WINDOWS {
    Windows :: #import "internal/bindings/windows-api/kernel";
} else #if OS != .WASM {
    Posix_Files :: #import "internal/bindings/posix/files";

    c_isatty :: Posix_Files.isatty;
}

forced :: (name: string) -> bool {
    value, _ := Env.read_variable(name);
    return value.count > 0 && value != "0";
}

is_terminal :: (stream: Stream) -> bool {
    #if OS == .WINDOWS {
        _, windows_terminal := Env.read_variable("WT_SESSION");
        _, ansicon := Env.read_variable("ANSICON");
        _, term := Env.read_variable("TERM");
        ansi := windows_terminal || ansicon || Env.read_variable("ConEmuANSI") == "ON" || term;
        mode: u32;
        handle := Windows.GetStdHandle(ifx stream == .ERROR then Windows.STD_ERROR_HANDLE else Windows.STD_OUTPUT_HANDLE);

        return ansi && Windows.GetConsoleMode(handle, *mode) != 0;
    } else #if OS == .WASM {
        return false;
    } else {
        return c_isatty(cast(s32) ifx stream == .ERROR then 2 else 1) != 0;
    }
}
