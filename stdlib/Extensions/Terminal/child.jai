// The child process on a pseudoterminal (a pseudoconsole on Windows) that a `Session` runs a shell in. Nonblocking: reading
// and writing never wait, so a UI frame can poll it.

#scope_export

// A child process and its PTY. Close it with `close_child`; do not copy a live one.
Child :: struct {
    // Nonblocking master descriptor, or -1 when closed.
    fd: s32 = -1;
    // Session leader of the child, or -1 when no child was started.
    pid: s32 = -1;
    // True once poll_child has reaped the child.
    exited: bool;
    // Native waitpid status on macOS and Linux, the process's exit code on Windows. Valid after exited becomes true.
    status: s32;
    // The Windows pseudoconsole, its two pipe ends and the child; all null elsewhere and when closed.
    windows: Windows_Handles;
}

// What a Windows child holds. Treat it as opaque.
Windows_Handles :: struct {
    console: *void;
    input: *void; // written to send keys
    output: *void; // read for the screen's bytes
    process: *void;
}

#scope_module

// Starts `shell` as an interactive shell, or with `-c command` when command is nonempty (`/c command` when `shell` is
// `cmd` or `cmd.exe`). On macOS and Linux the child inherits the environment with TERM=xterm-256color and the call
// should come before other threads start. On Windows the child runs on a pseudoconsole and writes the escape sequences
// a terminal emulator reads, and `shell` is a program found as `CreateProcess` finds it.
// The child starts in `directory` when one is given (on macOS and Linux a directory that cannot be entered makes the child
// exit with status 126). Returns false on setup failure, and on Windows before version 1809.
open_child :: (shell: string, command: string = "", cols: int = 80, rows: int = 24, directory: string = "") -> Child, bool {
    result: Child;

    #if OS == .MACOS || OS == .LINUX {
        if cols < 1 || rows < 1 || cols > 65535 || rows > 65535 return result, false;

        fd := posix_openpt(P_Files.O_RDWR | P_Files.O_NOCTTY);
        if fd < 0 return result, false;

        if grantpt(fd) != 0 || unlockpt(fd) != 0 {
            P_Files.close(fd);
            return result, false;
        }

        name := ptsname(fd);
        if !name {
            P_Files.close(fd);
            return result, false;
        }

        // Prepare all storage before fork: the child only calls async-signal-safe libc APIs.
        shell_z := to_c_string(shell);
        command_z := to_c_string(command);
        directory_z := to_c_string(directory);

        defer free(shell_z);
        defer free(command_z);
        defer free(directory_z);
        args: [4] *u8;
        args[0] = shell_z;
        args[1] = ifx command.count then cast(*u8) "-c\0".data else cast(*u8) "-i\0".data;
        if command.count args[2] = command_z;

        // Build envp before fork; keep inherited strings borrowed until exec.
        env: [..] *u8;

        defer array_free(env);
        #if OS == .MACOS inherited := native_environment().*;
        else inherited := P_Files.environ;
        index := 0;
        while inherited[index] {
            entry := inherited[index];
            if !begins_with(to_string(entry), "TERM=") array_add(*env, entry);
            index += 1;
        }

        array_add(*env, cast(*u8) "TERM=xterm-256color\0".data);
        array_add(*env, cast(*u8) null);

        slave := P_Files.open(name, P_Files.O_RDWR | P_Files.O_NOCTTY);
        if slave < 0 {
            P_Files.close(fd);
            return result, false;
        }

        size := Window_Size.{ cast(u16) rows, cast(u16) cols, 0, 0 };
        if native_ioctl(fd, SET_SIZE, *size) != 0 {
            P_Files.close(slave);
            P_Files.close(fd);
            return result, false;
        }

        pid := P_Files.fork();
        if pid == 0 {
            P_Files.close(fd);
            if P_Files.setsid() < 0 P_Files._exit(126);
            if native_ioctl(slave, SET_CTTY, cast(*void) null) < 0 P_Files._exit(126);
            for i: 0..2 if P_Files.dup2(slave, cast(s32) i) < 0 P_Files._exit(126);
            if slave > 2 P_Files.close(slave);

            if directory.count && P_Files.chdir(directory_z) != 0 P_Files._exit(126);

            P_Files.execve(shell_z, args.data, env.data);
            P_Files._exit(127);
        }

        P_Files.close(slave);

        if pid < 0 {
            P_Files.close(fd);
            return result, false;
        }

        if P_Files.fcntl(fd, P_Files.F_SETFL, P_Files.O_NONBLOCK) < 0 || P_Files.fcntl(fd, P_Files.F_SETFD, P_Files.FD_CLOEXEC) < 0 {
            P_Files.close(fd);
            P_Signals.kill(pid, P_Signals.SIGKILL);
            status: s32;

            P_Process.waitpid(pid, *status, 0);

            return result, false;
        }

        result.fd = fd;
        result.pid = pid;

        return result, true;
    } else #if OS == .WINDOWS {
        return open_windows_child(shell, command, cols, rows, directory);
    } else return result, false;
}

// Whether `child` was started and not yet closed: a descriptor on macOS and Linux, the pseudoconsole's pipes on Windows.
child_is_open :: (child: *Child) -> bool {
    #if OS == .WINDOWS return child.windows.input != null;
    else return child.fd >= 0;
}

// Reads available output: positive byte count, zero for would-block, -1 for EOF/error. On Windows the end comes once the
// child has exited and everything it wrote has been read.
// The caller owns `buffer`. `poll_child` separately reports the child's exit status.
read_child :: (child: *Child, buffer: [] u8) -> int {
    #if OS == .MACOS || OS == .LINUX {
        n := P_Files.read(child.fd, buffer.data, cast(P_Types.size_t) buffer.count);
        if n < 0 && (c_errno_address().* == P_Errno.EAGAIN || c_errno_address().* == P_Errno.EINTR) return 0;
        if n <= 0 return -1;
        return n;
    } else #if OS == .WINDOWS {
        return read_windows_session(child, buffer);
    } else return -1;
}

// Writes as much input as fits without blocking. Returns bytes written (zero on would-block).
// Keep the unwritten suffix and retry next frame.
write_child :: (child: *Child, text: string) -> int {
    #if OS == .MACOS || OS == .LINUX {
        n := P_Files.write(child.fd, text.data, cast(P_Types.size_t) text.count);
        return max(0, n);
    } else #if OS == .WINDOWS {
        return write_windows_session(child, text);
    } else return 0;
}

// Changes the PTY size. The kernel sends SIGWINCH to its foreground process group; on Windows the console resizes its buffer.
resize_child :: (child: *Child, cols: int, rows: int) -> bool {
    #if OS == .MACOS || OS == .LINUX {
        if cols < 1 || rows < 1 || cols > 65535 || rows > 65535 return false;
        size := Window_Size.{ cast(u16) rows, cast(u16) cols, 0, 0 };
        return native_ioctl(child.fd, SET_SIZE, *size) == 0;
    } else #if OS == .WINDOWS {
        return resize_windows_session(child, cols, rows);
    } else return false;
}

// Reaps the child without blocking. `status` is the native wait status on macOS and Linux, and the exit code on Windows.
poll_child :: (child: *Child) -> bool {
    #if OS == .MACOS || OS == .LINUX {
        if !child.exited && child.pid > 0 {
            if P_Process.waitpid(child.pid, *child.status, P_Process.WNOHANG) == child.pid child.exited = true;
        }
    } else #if OS == .WINDOWS {
        windows_poll_exit(child);
    }

    return child.exited;
}

// Closes the master, terminates a remaining child and reaps it. Safe on an empty child.
close_child :: (child: *Child) {
    #if OS == .MACOS || OS == .LINUX {
        if child.fd >= 0 P_Files.close(child.fd);

        if child.pid > 0 && !child.exited {
            P_Signals.kill(-child.pid, P_Signals.SIGHUP);
            P_Signals.kill(child.pid, P_Signals.SIGKILL);
            P_Process.waitpid(child.pid, *child.status, 0);
        }
    } else #if OS == .WINDOWS {
        close_windows_session(child);
    }

    child.* = .{};
}

#scope_file
#if OS == .WINDOWS {
    #load "child-windows.jai";
}

#if OS == .MACOS || OS == .LINUX {
    #import "String";
    P_Errno :: #import "internal/bindings/posix/errno";
    P_Files :: #import "internal/bindings/posix/files";
    P_Process :: #import "internal/bindings/posix/process";
    P_Signals :: #import "internal/bindings/posix/signals";
    P_Types :: #import "internal/bindings/posix/types";
    #import "internal/libc";

    P_Stdlib :: #import "internal/bindings/posix/stdlib";
    #if OS == .MACOS P_Platform :: #import "internal/bindings/posix/platform";

    posix_openpt :: P_Stdlib.posix_openpt;
    grantpt :: P_Stdlib.grantpt;
    unlockpt :: P_Stdlib.unlockpt;
    ptsname :: P_Stdlib.ptsname;

    P_Terminal :: #import "internal/bindings/posix/terminal";

    // `ioctl`'s request is an `unsigned long`, as wide as the headers of each target say.
    native_ioctl :: P_Terminal.ioctl;

    Window_Size :: struct {
        rows: u16;
        cols: u16;
        x: u16;
        y: u16;
    }

    #if OS == .MACOS {
        native_environment :: P_Platform._NSGetEnviron;
        SET_SIZE :: 0x80087467;
        SET_CTTY :: 0x20007461;
    } else {
        SET_SIZE :: 0x5414;
        SET_CTTY :: 0x540e;
    }
}
