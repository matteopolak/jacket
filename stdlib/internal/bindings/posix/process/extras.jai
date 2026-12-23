// Written by hand beside the generated declarations: the status macros of `wait`, whose bodies the generator does
// not expand.

#if OS == .LINUX || OS == .ANDROID {
    // Whether the process that `status` (from `wait`) describes dumped core when it was terminated by a signal.
    // Sources: [@spec-macos-sdk-sys-wait-h, WCOREDUMP]
    WCOREDUMP :: inline (status: s32) -> s32 {
        return status & 128;
    }
}

#if OS == .MACOS || OS == .IOS {
    // Whether the process that `status` (from `wait`) describes dumped core when it was terminated by a signal.
    // Sources: [@spec-macos-sdk-sys-wait-h, WCOREDUMP]
    WCOREDUMP :: inline (status: s32) -> s32 {
        return status & 128;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    // The exit code of a process that ended normally: the low 8 bits of what it passed to `exit`. Only meaningful when `WIFEXITED(status)` is true.
    // Sources: [@spec-macos-sdk-sys-wait-h, WEXITSTATUS]
    WEXITSTATUS :: inline (status: s32) -> s32 {
        return (status >> 8) & 255;
    }
}

#if OS == .MACOS || OS == .IOS {
    // The exit code of a process that ended normally: the low 8 bits of what it passed to `exit`. Only meaningful when `WIFEXITED(status)` is true.
    // Sources: [@spec-macos-sdk-sys-wait-h, WEXITSTATUS]
    WEXITSTATUS :: inline (status: s32) -> s32 {
        return (status >> 8) & 255;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    // Whether the child that `status` (from `waitpid`) describes was resumed by `SIGCONT`.
    // Sources: [@spec-macos-sdk-sys-wait-h, WIFCONTINUED]
    WIFCONTINUED :: inline (status: s32) -> bool {
        return status == 0xffff;
    }
}

#if OS == .MACOS || OS == .IOS {
    // Whether the child that `status` (from `waitpid`) describes was resumed by `SIGCONT`.
    // Sources: [@spec-macos-sdk-sys-wait-h, WIFCONTINUED]
    WIFCONTINUED :: inline (status: s32) -> bool {
        return (status & 127) == 127 && (status >> 8) == 19;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    // Whether the child that `status` (from `wait`) describes ended normally, by returning from `main` or calling `exit`.
    // Sources: [@spec-macos-sdk-sys-wait-h, WIFEXITED]
    WIFEXITED :: inline (status: s32) -> bool {
        return (status & 127) == 0;
    }
}

#if OS == .MACOS || OS == .IOS {
    // Whether the child that `status` (from `wait`) describes ended normally, by returning from `main` or calling `exit`.
    // Sources: [@spec-macos-sdk-sys-wait-h, WIFEXITED]
    WIFEXITED :: inline (status: s32) -> bool {
        return (status & 127) == 0;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    // Whether the child that `status` (from `wait`) describes was terminated by a signal; `WTERMSIG` names it.
    // Sources: [@spec-macos-sdk-sys-wait-h, WIFSIGNALED]
    WIFSIGNALED :: inline (status: s32) -> bool {
        return (status & 127) != 0 && (status & 127) != 127;
    }
}

#if OS == .MACOS || OS == .IOS {
    // Whether the child that `status` (from `wait`) describes was terminated by a signal; `WTERMSIG` names it.
    // Sources: [@spec-macos-sdk-sys-wait-h, WIFSIGNALED]
    WIFSIGNALED :: inline (status: s32) -> bool {
        return (status & 127) != 0 && (status & 127) != 127;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    // Whether the child that `status` (from `waitpid`) describes is stopped; `WSTOPSIG` names the signal.
    // Sources: [@spec-macos-sdk-sys-wait-h, WIFSTOPPED]
    WIFSTOPPED :: inline (status: s32) -> bool {
        return (status & 255) == 127;
    }
}

#if OS == .MACOS || OS == .IOS {
    // Whether the child that `status` (from `waitpid`) describes is stopped; `WSTOPSIG` names the signal.
    // Sources: [@spec-macos-sdk-sys-wait-h, WIFSTOPPED]
    WIFSTOPPED :: inline (status: s32) -> bool {
        return (status & 127) == 127 && (status >> 8) != 19;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    // The signal that stopped the child that `status` describes. Only meaningful when `WIFSTOPPED(status)` is true.
    // Sources: [@spec-macos-sdk-sys-wait-h, WSTOPSIG]
    WSTOPSIG :: inline (status: s32) -> s32 {
        return (status >> 8) & 255;
    }
}

#if OS == .MACOS || OS == .IOS {
    // The signal that stopped the child that `status` describes. Only meaningful when `WIFSTOPPED(status)` is true.
    // Sources: [@spec-macos-sdk-sys-wait-h, WSTOPSIG]
    WSTOPSIG :: inline (status: s32) -> s32 {
        return status >> 8;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    // The signal that terminated the child that `status` describes. Only meaningful when `WIFSIGNALED(status)` is true.
    // Sources: [@spec-macos-sdk-sys-wait-h, WTERMSIG]
    WTERMSIG :: inline (status: s32) -> s32 {
        return status & 127;
    }
}

#if OS == .MACOS || OS == .IOS {
    // The signal that terminated the child that `status` describes. Only meaningful when `WIFSIGNALED(status)` is true.
    // Sources: [@spec-macos-sdk-sys-wait-h, WTERMSIG]
    WTERMSIG :: inline (status: s32) -> s32 {
        return status & 127;
    }
}
