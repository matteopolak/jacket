// Nonblocking pseudoterminal sessions: a child process on a PTY on macOS and Linux, and on a pseudoconsole (ConPTY) on
// Windows 10 version 1809 and later.
// @experimental

#import "Basic";

// A child process and its PTY. Close with `close_session`; do not copy live sessions.
Session :: struct {
    // Nonblocking master descriptor, or -1 when closed.
    fd: s32 = -1;
    // Child session leader, or -1 when no child was started.
    pid: s32 = -1;
    // True once poll_exit has reaped the child.
    exited: bool;
    // Native waitpid status on macOS and Linux, the process's exit code on Windows. Valid after exited becomes true.
    status: s32;
    // The Windows pseudoconsole, its two pipe ends and the child; all null elsewhere and when closed.
    windows: Windows_Handles;
}

// What a Windows session holds. Treat it as opaque.
Windows_Handles :: struct {
    console: *void;
    input: *void; // written to send keys
    output: *void; // read for the screen's bytes
    process: *void;
}

// Starts `shell` as an interactive shell, or with `-c command` when command is nonempty (`/c command` when `shell` is
// `cmd` or `cmd.exe`). On macOS and Linux the child inherits the environment with TERM=xterm-256color and the call
// should come before other threads start. On Windows the child runs on a pseudoconsole and writes the escape sequences
// a terminal emulator reads, and `shell` is a program found as `CreateProcess` finds it.
// The child starts in `directory` when one is given (on macOS and Linux a directory that cannot be entered makes the child
// exit with status 126). Returns false on setup failure, and on Windows before version 1809.
// ```jai,no_run
// session, ok := open_session("/bin/sh", "printf hello", 80, 24);
// if ok close_session(*session);
// ```
open_session :: (shell: string, command: string = "", cols: int = 80, rows: int = 24, directory: string = "") -> Session, bool {
    result: Session;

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
        return open_windows_session(shell, command, cols, rows, directory);
    } else return result, false;
}

// Reads available output: positive byte count, zero for would-block, -1 for EOF/error. On Windows the end comes once the
// child has exited and everything it wrote has been read.
// The caller owns `buffer`. `poll_exit` separately reports the child's exit status.
read_session :: (session: *Session, buffer: [] u8) -> int {
    #if OS == .MACOS || OS == .LINUX {
        n := P_Files.read(session.fd, buffer.data, cast(P_Types.size_t) buffer.count);
        if n < 0 && (c_errno_address().* == P_Errno.EAGAIN || c_errno_address().* == P_Errno.EINTR) return 0;
        if n <= 0 return -1;
        return n;
    } else #if OS == .WINDOWS {
        return read_windows_session(session, buffer);
    } else return -1;
}

// Writes as much input as fits without blocking. Returns bytes written (zero on would-block).
// Keep the unwritten suffix and retry next frame.
write_session :: (session: *Session, text: string) -> int {
    #if OS == .MACOS || OS == .LINUX {
        n := P_Files.write(session.fd, text.data, cast(P_Types.size_t) text.count);
        return max(0, n);
    } else #if OS == .WINDOWS {
        return write_windows_session(session, text);
    } else return 0;
}

// Changes the PTY size. The kernel sends SIGWINCH to its foreground process group; on Windows the console resizes its buffer.
resize_session :: (session: *Session, cols: int, rows: int) -> bool {
    #if OS == .MACOS || OS == .LINUX {
        if cols < 1 || rows < 1 || cols > 65535 || rows > 65535 return false;
        size := Window_Size.{ cast(u16) rows, cast(u16) cols, 0, 0 };
        return native_ioctl(session.fd, SET_SIZE, *size) == 0;
    } else #if OS == .WINDOWS {
        return resize_windows_session(session, cols, rows);
    } else return false;
}

// Reaps the child without blocking. `status` is the native wait status on macOS and Linux, and the exit code on Windows.
poll_exit :: (session: *Session) -> bool {
    #if OS == .MACOS || OS == .LINUX {
        if !session.exited && session.pid > 0 {
            if P_Process.waitpid(session.pid, *session.status, P_Process.WNOHANG) == session.pid session.exited = true;
        }
    } else #if OS == .WINDOWS {
        windows_poll_exit(session);
    }

    return session.exited;
}

// Closes the master, terminates a remaining child and reaps it. Safe on an empty session.
close_session :: (session: *Session) {
    #if OS == .MACOS || OS == .LINUX {
        if session.fd >= 0 P_Files.close(session.fd);

        if session.pid > 0 && !session.exited {
            P_Signals.kill(-session.pid, P_Signals.SIGHUP);
            P_Signals.kill(session.pid, P_Signals.SIGKILL);
            P_Process.waitpid(session.pid, *session.status, 0);
        }
    } else #if OS == .WINDOWS {
        close_windows_session(session);
    }

    session.* = .{};
}

#scope_file
#if OS == .WINDOWS {
    #load "windows.jai";
}

#if OS == .MACOS || OS == .LINUX {
    #import "String";
    P_Errno :: #import "internal/bindings/posix/errno";
    P_Files :: #import "internal/bindings/posix/files";
    P_Process :: #import "internal/bindings/posix/process";
    P_Signals :: #import "internal/bindings/posix/signals";
    P_Types :: #import "internal/bindings/posix/types";
    #import "internal/libc";

    libc :: #library,system "c";
    posix_openpt :: (flags: s32) -> s32 #foreign libc;
    grantpt :: (fd: s32) -> s32 #foreign libc;
    unlockpt :: (fd: s32) -> s32 #foreign libc;
    ptsname :: (fd: s32) -> *u8 #foreign libc;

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
        native_environment :: () -> ***u8 #foreign libc "_NSGetEnviron";
        SET_SIZE :: 0x80087467;
        SET_CTTY :: 0x20007461;
    } else {
        SET_SIZE :: 0x5414;
        SET_CTTY :: 0x540e;
    }
}
