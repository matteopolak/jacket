// Names that the C headers cannot give on every platform. On macOS a record and a function share the name
// `stat`, and likewise `sigaction`, so `stat_path` and `change_signal_action` are the calls that work everywhere.

#if OS == .MACOS || OS == .IOS {
    // The status record of a file, named as on the other platforms.
    stat_t :: stat;

    // Fills `buf` with the status of the file at `path`, following symbolic links.
    stat_path :: stat_;

    // The signal action record, named as on the other platforms.
    sigaction_t :: sigaction;

    // Installs the action `act` for `signum` and stores the previous one in `old`.
    change_signal_action :: sigaction_;

    // The standard streams, which the macOS headers name `__stdinp`, `__stdoutp` and `__stderrp`.
    #scope_file
    libc :: #library,system "c"; @native(external)
    #scope_export

    stdin: *FILE #elsewhere libc "__stdinp";
    stdout: *FILE #elsewhere libc "__stdoutp";
    stderr: *FILE #elsewhere libc "__stderrp";
} else {
    // Fills `buf` with the status of the file at `path`, following symbolic links.
    stat_path :: stat;

    // Installs the action `act` for `signum` and stores the previous one in `old`.
    change_signal_action :: sigaction;
}
