// Writes `data` to the child's standard input and returns `(success, bytes_written)`.
//
// It blocks until the pipe takes everything, so a child that does not read can hold the caller once the pipe is full. It
// fails with the number of bytes that did go in when the input is closed, which is the case once the child has closed it or exited (a closed pipe does not
// raise a signal in the caller). Empty data succeeds with `0`.
//
// There is no procedure to close only the input on Unix targets; a child that reads until end of file sees it when the `Process` is released with `deinit`, and `run_command` closes it at once.
//
// ```jai,only(linux, macos)
// process: Process;
// assert(create_process(*process, "/bin/sh", "-c", "read line; printf 'got:%s' \"$line\"", capture_and_return_output = true));
// defer deinit(*process);
//
// line: [4] u8 = .[97, 98, 99, 10]; // "abc\n"
// ok, written := write_to_process(*process, line);
// assert(ok && written == 4);
//
// output: [64] u8;
// errors: [64] u8;
// read_ok, out_count, err_count := read_from_process(*process, output, errors, 5000);
// assert(read_ok && to_string(output.data, out_count) == "got:abc");
// ```
// Sources: [@breush/sloubi-chess, src/display/uci.jai:288], [@danieltan1517/orange-xiangqi, build.jai:203], [@cyanmargh/raylib-jai-universal, examples/video_builder.jai:52]
write_to_process :: (process: *Process, data: [] u8) -> success: bool, bytes_written: int {
    if process.input.handle < 0 || data.count < 0 return false, 0;
    if data.count == 0 return true, 0;

    total := 0;

    // A signal can end a write part of the way through.
    while total < data.count {
        ok, count := protected_write(process.input.handle, data.data + total, data.count - total);
        if !ok || count <= 0 return false, total + max(count, 0);

        total += count;
    }

    return true, total;
}

// Reads what is available now from one pipe of a process into `buffer`, without waiting, and returns `(success, bytes_read)`.
//
// `0` bytes with `success` means nothing is there yet, or the end: check `pipe.eof`, which turns `true` once the child has closed
// its end and the read found nothing more. A pipe that was already at its end, or never captured, succeeds with `0`. It fails with a
// closed pipe or an empty buffer. Use `read_from_process` to wait for data on both pipes.
// Sources: [@valigo-2025-10-15-test-runner-from-scratch-advanced, 1:48:29], [@jblow-stream-2022-11-01-delivering-value-people, 0:07:15], [@rluba/cluster, cluster.jai:299]
read_pipe :: (pipe: *Process.Pipe, buffer: [] u8) -> success: bool, bytes_read: int {
    if pipe.eof return true, 0;
    if pipe.handle < 0 || buffer.count <= 0 return false, 0;

    while true {
        count := Posix_Api_Files.read(pipe.handle, buffer.data, cast(Posix_Api_Types.size_t) buffer.count);
        if count >= 0 {
            if count == 0 pipe.eof = true;
            return true, count;
        }

        code := Posix_Api_Errno.errno();
        if code == Posix_Api_Errno.EINTR continue;
        if code == Posix_Api_Errno.EAGAIN || code == Posix_Api_Errno.EWOULDBLOCK return true, 0;

        return false, 0;
    }

    return false, 0;
}

// Waits up to `timeout_ms` for the child's output or error and reads what arrived into the two buffers: `(success, output_bytes, error_bytes)`.
//
// A `timeout_ms` of `0` only looks, and `-1` (the default) waits for ever. Nothing arriving in time is a success with `0` and `0`.
// A pipe already at its end, or whose buffer is empty, is skipped, and with both skipped it returns at once. Each call
// reads at most one buffer's worth from each pipe, so loop until `process.output.eof` and `process.error.eof` for all of it,
// and give the loop a time limit of its own.
// Sources: [@valigo-2025-10-15-test-runner-from-scratch-advanced, 2:35:22], [@jblow-stream-2022-11-01-delivering-value-people, 0:51:30], [@gufnz/jaimodules-jai_parser, examples/service_foundations_test.jai:478]
read_from_process :: (process: *Process, output_buffer: [] u8, error_buffer: [] u8, timeout_ms := -1) -> success: bool, output_bytes: int, error_bytes: int {
    fds: [2] Posix_Api_Poll.pollfd;
    fds[0].fd = -1;
    fds[1].fd = -1;
    if !process.output.eof && output_buffer.count > 0 fds[0].fd = process.output.handle;
    if !process.error.eof && error_buffer.count > 0 fds[1].fd = process.error.handle;
    if fds[0].fd < 0 && fds[1].fd < 0 return true, 0, 0;
    for *fd: fds fd.events = cast(s16) (Posix_Api_Poll.POLLIN | Posix_Api_Poll.POLLHUP);

    ready := poll_timeout(fds, timeout_ms);
    if ready < 0 return false, 0, 0;
    if ready == 0 return true, 0, 0;

    output_bytes: s64;
    error_bytes: s64;
    success := true;

    if fds[0].revents != 0 {
        ok, count := read_pipe(*process.output, output_buffer);
        success = success && ok;
        output_bytes = count;
    }

    if fds[1].revents != 0 {
        ok, count := read_pipe(*process.error, error_buffer);
        success = success && ok;
        error_bytes = count;
    }

    return success, output_bytes, error_bytes;
}

// The state of the child as `(success, result)`, waiting up to `timeout_ms` for it to finish. `0` only checks and `-1` (the
// default) waits for ever.
//
// While it runs the result is `STILL_RUNNING`. Once it has ended the result is `EXITED` or `SIGNALED` and repeating the call gives
// the same answer. A process never started is `UNSTARTED`. `success` is `false` when the system could not tell, and
// then the result is empty. The child is collected when this reports it finished, so output left in the pipes can still be read afterwards.
// Sources: [@valigo-2025-10-15-test-runner-from-scratch-advanced, 0:46:20], [@cooldove/jl, src/main.jai:433], [@cyanmargh/raylib-jai-universal, examples/video_builder.jai:47]
get_process_result :: (process: *Process, timeout_ms := -1) -> success: bool, Process_Result {
    state := find_state(process);
    if !state return true, Process_Result.{ type = .UNSTARTED };
    if state.ready return !state.failed, state.result;

    deadline: s64;

    if timeout_ms > 0 {
        now, ok := clock_milliseconds();
        if !ok return false, Process_Result.{};
        deadline = now + min(timeout_ms, 0x7fffffffffffffff - now);
    }

    // The system gives a parent nothing to wait on with a time limit, so look often at first (short commands end promptly),
    // then every 10 ms.
    nap: s64 = 1;
    status: s32;

    while true {
        waited := wait_child(process.pid, *status, Posix_Api_Process.WNOHANG);

        if waited == process.pid break;

        if waited < 0 {
            state.failed = true;
            state.ready = true;
            release_lifeline(state);
            return false, Process_Result.{};
        }

        if timeout_ms == 0 return true, Process_Result.{ type = .STILL_RUNNING };

        wait_for := nap;

        if timeout_ms > 0 {
            now, ok := clock_milliseconds();
            if !ok return false, Process_Result.{};
            if now >= deadline return true, Process_Result.{ type = .STILL_RUNNING };
            wait_for = min(nap, deadline - now);
        }

        poll_timeout(.[], wait_for);
        nap = min(nap * 2, 10);
    }

    state.ready = true;
    release_lifeline(state);

    if Posix_Api_Process.WIFEXITED(status) state.result = .{ type = .EXITED, exit_code = Posix_Api_Process.WEXITSTATUS(status) };
    else if Posix_Api_Process.WIFSIGNALED(status) state.result = .{ type = .SIGNALED, signal = Posix_Api_Process.WTERMSIG(status) };
    else {
        state.failed = true;
        return false, Process_Result.{};
    }

    return true, state.result;
}

#scope_module
clock_milliseconds :: () -> s64, bool #no_context {
    value: Posix_Api_Types.timespec;
    if Posix_Api_Time.clock_gettime(cast(Posix_Api_Time.clockid_t) Posix_Api_Time.CLOCK_MONOTONIC, *value) != 0 return 0, false;
    return value.tv_sec * 1000 + value.tv_nsec / 1000000, true;
}

poll_timeout :: (fds: [] Posix_Api_Poll.pollfd, timeout: s64) -> s32 {
    deadline: s64;

    if timeout >= 0 {
        now, ok := clock_milliseconds();
        if !ok return -1;
        deadline = now + min(timeout, 0x7fffffffffffffff - now);
    }

    while true {
        interval: s32 = -1;

        if timeout >= 0 {
            now, ok := clock_milliseconds();
            if !ok return -1;
            interval = cast(s32) clamp(deadline - now, cast(s64) 0, cast(s64) 0x7fffffff);
        }

        result := Posix_Api_Poll.poll(fds.data, cast(Posix_Api_Poll.nfds_t) fds.count, interval);
        if result == 0 && timeout > 0 {
            now, ok := clock_milliseconds();
            if !ok return -1;
            if now < deadline continue;
        }

        if result >= 0 || Posix_Api_Errno.errno() != Posix_Api_Errno.EINTR return result;
    }

    return -1;
}

protected_write :: (fd: s32, data: *void, count: s64) -> bool, s64 {
    // Darwin sends the SIGPIPE of a pipe to the process, not to the writing thread, so blocking it here would leave any
    // other thread to take it. The pipe is told to raise none.
    #if OS == .MACOS || OS == .IOS {
        if Posix_Api_Files.fcntl(fd, Posix_Api_Files.F_SETNOSIGPIPE, cast(s32) 1) != 0 return false, 0;
    }

    mask: Posix_Api_Signals.sigset_t;
    old: Posix_Api_Signals.sigset_t;
    pending: Posix_Api_Signals.sigset_t;

    if Posix_Api_Signals.sigemptyset(*mask) != 0 || Posix_Api_Signals.sigaddset(*mask, Posix_Api_Signals.SIGPIPE) != 0 return false, 0;
    if c_pthread_sigmask(Posix_Api_Signals.SIG_BLOCK, *mask, *old) != 0 return false, 0;

    if Posix_Api_Signals.sigpending(*pending) != 0 {
        restored := c_pthread_sigmask(Posix_Api_Signals.SIG_SETMASK, *old, null);
        if restored != 0 context.logger("signal mask restoration failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        return false, 0;
    }

    existed := Posix_Api_Signals.sigismember(*pending, Posix_Api_Signals.SIGPIPE) != 0;
    sent: s64;

    while true {
        sent = Posix_Api_Files.write(fd, data, cast(Posix_Api_Types.size_t) count);
        if sent >= 0 || Posix_Api_Errno.errno() != Posix_Api_Errno.EINTR break;
    }

    error := Posix_Api_Errno.errno();
    valid := true;

    if sent < 0 && error == Posix_Api_Errno.EPIPE && !existed {
        if Posix_Api_Signals.sigpending(*pending) != 0 valid = false;
        else if Posix_Api_Signals.sigismember(*pending, Posix_Api_Signals.SIGPIPE) != 0 {
            signal: s32;
            if Posix_Api_Signals.sigwait(*mask, *signal) != 0 valid = false;
        }
    }

    if c_pthread_sigmask(Posix_Api_Signals.SIG_SETMASK, *old, null) != 0 valid = false;

    Posix_Api_Set_Errno.set_errno(error);
    if sent < 0 return false, 0;

    return valid, sent;
}

#scope_file
#if OS == .MACOS || OS == .IOS {
    Posix_Api_Threads :: #import "internal/bindings/posix/threads";

    c_pthread_sigmask :: Posix_Api_Threads.pthread_sigmask;
} else {
    c_pthread_sigmask :: Posix_Api_Signals.pthread_sigmask;
}
