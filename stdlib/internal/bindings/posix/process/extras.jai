// Written by hand beside the generated declarations: the status macros of `wait`, whose bodies the generator does
// not expand.

#if OS == .LINUX || OS == .ANDROID {
    WCOREDUMP :: inline (status: s32) -> s32 {
        return status & 128;
    }
}

#if OS == .MACOS {
    WCOREDUMP :: inline (status: s32) -> s32 {
        return status & 128;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    WEXITSTATUS :: inline (status: s32) -> s32 {
        return (status >> 8) & 255;
    }
}

#if OS == .MACOS {
    WEXITSTATUS :: inline (status: s32) -> s32 {
        return (status >> 8) & 255;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    WIFCONTINUED :: inline (status: s32) -> bool {
        return status == 0xffff;
    }
}

#if OS == .MACOS {
    WIFCONTINUED :: inline (status: s32) -> bool {
        return (status & 127) == 127 && (status >> 8) == 19;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    WIFEXITED :: inline (status: s32) -> bool {
        return (status & 127) == 0;
    }
}

#if OS == .MACOS {
    WIFEXITED :: inline (status: s32) -> bool {
        return (status & 127) == 0;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    WIFSIGNALED :: inline (status: s32) -> bool {
        return (status & 127) != 0 && (status & 127) != 127;
    }
}

#if OS == .MACOS {
    WIFSIGNALED :: inline (status: s32) -> bool {
        return (status & 127) != 0 && (status & 127) != 127;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    WIFSTOPPED :: inline (status: s32) -> bool {
        return (status & 255) == 127;
    }
}

#if OS == .MACOS {
    WIFSTOPPED :: inline (status: s32) -> bool {
        return (status & 127) == 127 && (status >> 8) != 19;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    WSTOPSIG :: inline (status: s32) -> s32 {
        return (status >> 8) & 255;
    }
}

#if OS == .MACOS {
    WSTOPSIG :: inline (status: s32) -> s32 {
        return status >> 8;
    }
}

#if OS == .LINUX || OS == .ANDROID {
    WTERMSIG :: inline (status: s32) -> s32 {
        return status & 127;
    }
}

#if OS == .MACOS {
    WTERMSIG :: inline (status: s32) -> s32 {
        return status & 127;
    }
}
