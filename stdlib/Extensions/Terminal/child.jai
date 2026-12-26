// The child process on a pseudoterminal (a pseudoconsole on Windows), for a program that wants the terminal's bytes
// itself; `Session` runs its shell on this and draws the bytes into a grid. Nonblocking: reading and writing never wait,
// so a UI frame can poll it.

#scope_export

// A child process and its pseudoterminal. Make one with `open_child` and close it with `close_child`; do not copy a live
// one. A program may read `pid`, `exited` and `status`; the other fields belong to the module.
//
// ```jai,only(linux, macos)
// child, ok := open_child("/bin/sh", "exit 3");
// assert(ok && child.pid > 0);
// defer close_child(*child);
//
// while !poll_exit(*child) sleep_milliseconds(2);
// assert(child.exited && child.status >> 8 == 3);
// ```
Child :: struct {
    // Nonblocking master descriptor, or -1 when closed.
    fd: s32 = -1;
    // Session leader of the child, or -1 when no child was started.
    pid: s32 = -1;
    // True once poll_exit has reaped the child.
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

// Starts `shell` as an interactive shell, or with `-c command` when command is nonempty (`/c command` when `shell` is
// `cmd` or `cmd.exe`). On macOS and Linux the child inherits the environment with TERM=xterm-256color and the call
// should come before other threads start. On Windows the child runs on a pseudoconsole and writes the escape sequences
// a terminal emulator reads, and `shell` is a program found as `CreateProcess` finds it.
// The child starts in `directory` when one is given (on macOS and Linux a directory that cannot be entered makes the child
// exit with status 126). Returns false on setup failure, and on Windows before version 1809.
//
// ```jai,only(linux, macos)
// #import "String";
// child, ok := open_child("/bin/sh", "stty size", cols = 40, rows = 9);
// assert(ok);
// defer close_child(*child);
//
// buffer: [64] u8;
// n := 0;
// while n == 0 {
//     n = read_child(*child, buffer);
//     if n == 0 sleep_milliseconds(2);
// }
// assert(n > 0 && begins_with(.{ n, buffer.data }, "9 40"));
// ```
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

// Reads available output as the child wrote it: a positive byte count, 0 when nothing is waiting, or -1 at the end (or
// once closed). On Windows the end comes once the child has exited and everything it wrote has been read. The caller owns
// `buffer`, and `poll_exit` separately reports the exit status. Do not read a `Session`'s child that `pump` also reads:
// each byte goes to one of the two.
//
// ```jai,only(linux, macos)
// #import "String";
// child, ok := open_child("/bin/sh", "printf hi");
// assert(ok);
// defer close_child(*child);
//
// output: [..] u8;
// defer array_free(output);
// buffer: [256] u8;
// while true {
//     n := read_child(*child, buffer);
//     if n < 0 break;
//     if n == 0 sleep_milliseconds(2);
//     for 0..n - 1 array_add(*output, buffer[it]);
// }
// assert(begins_with(.{ output.count, output.data }, "hi"));
// ```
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

// Writes as much of `text` as fits without blocking. `accepted` is the bytes taken, perhaps fewer than `text` has and
// perhaps none; keep the rest and write it later. `open` is false once the child takes no more input, so stop retrying.
// A child busy writing reads nothing until its output is read, so read while you retry.
//
// ```jai,only(linux, macos)
// child, ok := open_child("/bin/sh", "read line; echo got $line");
// assert(ok);
// defer close_child(*child);
//
// text := "hello\n";
// sent := 0;
// buffer: [256] u8;
// while sent < text.count {
//     accepted, open := write_child(*child, .{ text.count - sent, text.data + sent });
//     if !open break;
//     sent += accepted;
//     while read_child(*child, buffer) > 0 {}
//     if accepted == 0 sleep_milliseconds(2);
// }
// assert(sent == text.count);
// ```
write_child :: (child: *Child, text: string) -> accepted: int, open: bool {
    #if OS == .MACOS || OS == .LINUX {
        n := P_Files.write(child.fd, text.data, cast(P_Types.size_t) text.count);

        if n < 0 {
            error := c_errno_address().*;
            if error != P_Errno.EAGAIN && error != P_Errno.EINTR return 0, false;
            n = 0;
        }

        // Nothing taken: the buffer is full, or nobody is left to empty it.
        return n, n > 0 || !poll_exit(child);
    } else #if OS == .WINDOWS {
        accepted, open := write_windows_session(child, text);
        return accepted, open;
    } else return 0, false;
}

// Changes the terminal's size. On macOS and Linux its foreground process group gets SIGWINCH; on Windows the console
// resizes its buffer. Returns false for a size out of range or a closed child.
//
// ```jai,only(linux, macos)
// child, ok := open_child("/bin/sh", "sleep 5");
// assert(ok);
// defer close_child(*child);
//
// assert(resize_child(*child, 100, 30));
// assert(!resize_child(*child, 0, 30));
// ```
resize_child :: (child: *Child, cols: int, rows: int) -> bool {
    #if OS == .MACOS || OS == .LINUX {
        if cols < 1 || rows < 1 || cols > 65535 || rows > 65535 return false;
        size := Window_Size.{ cast(u16) rows, cast(u16) cols, 0, 0 };
        return native_ioctl(child.fd, SET_SIZE, *size) == 0;
    } else #if OS == .WINDOWS {
        return resize_windows_session(child, cols, rows);
    } else return false;
}

// Whether the child has exited, reaping it without blocking the first time it has. `status` is then the native wait
// status on macOS and Linux, and the exit code on Windows. Output may still be waiting for `read_child`.
//
// ```jai,only(linux, macos)
// child, ok := open_child("/bin/sh", "exit 0");
// assert(ok);
// defer close_child(*child);
//
// while !poll_exit(*child) sleep_milliseconds(2);
// assert(child.status == 0);
// ```
poll_exit :: (child: *Child) -> bool {
    #if OS == .MACOS || OS == .LINUX {
        if !child.exited && child.pid > 0 {
            if P_Process.waitpid(child.pid, *child.status, P_Process.WNOHANG) == child.pid child.exited = true;
        }
    } else #if OS == .WINDOWS {
        windows_poll_exit(child);
    }

    return child.exited;
}

// Closes the terminal, ends a child still running and reaps it, leaving `child` empty. The child is hung up on and
// has half a second to end before it is killed. Safe on an empty child, so
// closing twice does nothing.
//
// ```jai,only(linux, macos)
// child, ok := open_child("/bin/sh", "sleep 60");
// assert(ok);
// close_child(*child);
// close_child(*child);
// assert(child.pid == -1);
// ```
close_child :: (child: *Child) {
    #if OS == .MACOS || OS == .LINUX {
        if child.fd >= 0 P_Files.close(child.fd);

        if child.pid > 0 && !child.exited {
            P_Signals.kill(-child.pid, P_Signals.SIGHUP);

            // A shell saves its history and runs its traps on the hangup: give it a moment before it is killed.
            for 1..HANGUP_GRACE_MILLISECONDS / 5 {
                if poll_exit(child) break;

                Basic.sleep_milliseconds(5);
            }

            if !child.exited {
                P_Signals.kill(child.pid, P_Signals.SIGKILL);
                P_Process.waitpid(child.pid, *child.status, 0);
            }
        }
    } else #if OS == .WINDOWS {
        close_windows_session(child);
    }

    child.* = .{};
}

#scope_module

// Whether `child` was started and not yet closed: a descriptor on macOS and Linux, the pseudoconsole's pipes on Windows.
child_is_open :: (child: *Child) -> bool {
    #if OS == .WINDOWS return child.windows.input != null;
    else return child.fd >= 0;
}

#scope_file
HANGUP_GRACE_MILLISECONDS :: 500;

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
