// Starts the program `args[0]` with the arguments `args[1..]` and returns `true` once it is running; the result comes later from
// `get_process_result`. `process` must be a fresh `Process` that stays at its address until `deinit`.
//
// It returns `false`, with nothing running, when there is no program name, when `process` is already in use, or when the
// program cannot be started (a missing file leaves `ENOENT` in the error code). On Unix targets the program is looked up on
// `PATH` and run directly, with no shell.
//
// - `working_directory`, if not empty, becomes the child's current directory.
// - With `capture_and_return_output` the child's output and error are pipes you read from the `Process`; without it the child
//   shares this program's own. Its input is always a pipe.
// - With `kill_process_if_parent_exits` (the default) the child is killed if this program ends without calling `deinit`; turn it
//   off for a child that should live on.
// - `arg_quoting` matters only on Windows, see `Process_Argument_Quoting`.
//
// A child that fills an output pipe nobody reads blocks until someone does, so read with `read_from_process` while it runs.
//
// ```jai,only(linux, macos)
// process: Process;
// assert(create_process(*process, "/bin/sh", "-c", "printf ready", capture_and_return_output = true));
// defer deinit(*process);
//
// output: [64] u8;
// errors: [64] u8;
// ok, out_count, err_count := read_from_process(*process, output, errors, 5000);
// assert(ok && err_count == 0 && to_string(output.data, out_count) == "ready");
//
// finished, result := get_process_result(*process, 5000);
// assert(finished && result.type == .EXITED && result.exit_code == 0);
// ```
// Sources: [@valigo-2026-06-16-power-simplicity-jai, 0:11:26], [@valigo-2025-10-15-test-runner-from-scratch-advanced, 0:44:23], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:57:49]
create_process :: (process: *Process, args: ..string, working_directory := "", capture_and_return_output := false, arg_quoting := Process_Argument_Quoting.QUOTE_IF_NEEDED, kill_process_if_parent_exits := true) -> success: bool {
    if args.count == 0 || args[0].count == 0 || process.pid != 0 return false;

    handles: Launch_Handles;

    defer cleanup_handles(*handles);
    if !new_pipe(*handles.input) return false;
    if capture_and_return_output && (!new_pipe(*handles.output) || !new_pipe(*handles.error)) return false;
    if !new_pipe(*handles.control) || !new_pipe(*handles.launch) || !new_pipe(*handles.result) return false;

    argv: [..] *u8;

    defer {
        for arg: argv if arg free(arg);
        array_free(argv);
    }

    for arg: args array_add(*argv, to_c_string(arg));

    array_add(*argv, cast(*u8) null);
    directory := to_c_string(working_directory);

    defer free(directory);
    registry_acquire();
    supervisor := Posix_Api_Files.fork();
    if supervisor != 0 registry_release();
    if supervisor < 0 return false;

    if supervisor == 0 {
        close_inherited_process_descriptors();
        child_close(handles.input[1]);
        child_close(handles.output[0]);
        child_close(handles.error[0]);
        child_close(handles.control[1]);
        child_close(handles.launch[0]);
        child_close(handles.result[0]);
        supervise(handles, argv.data, directory, working_directory.count > 0, kill_process_if_parent_exits);
        Posix_Api_Files._exit(125);
    }

    close_fd(*handles.input[0]);
    close_fd(*handles.output[1]);
    close_fd(*handles.error[1]);
    close_fd(*handles.control[0]);
    close_fd(*handles.launch[1]);
    close_fd(*handles.result[1]);
    launch: Launch_Packet;
    received := read_exact(handles.launch[0], *launch, size_of(Launch_Packet));

    close_fd(*handles.launch[0]);

    if !received || launch.error != 0 || launch.pid <= 0 {
        status: s32;
        waited := wait_child(supervisor, *status, 0);

        if waited != supervisor context.logger("process supervisor could not be reaped\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        if launch.error != 0 Posix_Api_Set_Errno.set_errno(cast(Posix_Api_Errno.OS_Error_Code) launch.error);

        return false;
    }

    state := cast(*Process_State) context.allocator.proc(.ALLOCATE, size_of(Process_State), 0, null, context.allocator.data);
    if !state {
        command: u8 = 1;
        sent, bytes := protected_write(handles.control[1], *command, 1);
        status: s32;
        waited := wait_child(supervisor, *status, 0);

        if !sent || bytes != 1 || waited != supervisor context.logger("process cleanup after allocation failure failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });

        return false;
    }

    state.* = .{};
    state.process = process;
    state.allocator = context.allocator;
    state.supervisor = supervisor;
    state.control = handles.control[1];
    state.result_fd = handles.result[0];
    handles.control[1] = -1;
    handles.result[0] = -1;
    process.pid = launch.pid;
    process.input.handle = handles.input[1];
    handles.input[1] = -1;
    process.input.eof = false;
    process.output.handle = handles.output[0];
    handles.output[0] = -1;
    process.error.handle = handles.error[0];
    handles.error[0] = -1;
    process.output.eof = !capture_and_return_output;
    process.error.eof = !capture_and_return_output;
    registry_acquire();
    state.next = registry;
    registry = state;
    registry_release();

    if capture_and_return_output && (!make_nonblocking(process.output.handle) || !make_nonblocking(process.error.handle)) {
        cancel_or_report(process);
        deinit(process);
        return false;
    }

    return true;
}

// Asks the supervisor to kill the child, and returns whether the request was sent: `false` for a process that is not running or
// whose result is already known. The child dies soon after, not instantly; collect it with `get_process_result`. On Unix
// targets the signal is `SIGKILL`, so the result is `SIGNALED` with `9`; on Windows the process is terminated and the result is `EXITED`.
//
// ```jai,only(linux, macos)
// process: Process;
// assert(create_process(*process, "/bin/sleep", "30"));
// defer deinit(*process);
//
// ok, result := get_process_result(*process, 0);
// assert(ok && result.type == .STILL_RUNNING);
// assert(kill_process(*process));
// ok, result = get_process_result(*process, 5000);
// assert(ok && result.type == .SIGNALED && result.signal == 9);
// assert(!kill_process(*process)); // it is over
// ```
// Sources: [@valigo-2025-10-15-test-runner-from-scratch-advanced, 0:46:28], [@electro593/just-an-idea, server/src/lsp.jai:210], [@kevinw/jai-gpu, build.jai:161]
kill_process :: (process: *Process) -> bool {
    state := find_state(process);
    if !state || state.ready return false;

    command: u8 = 1;
    success, count := protected_write(state.control, *command, 1);

    return success && count == 1;
}

// Releases a `Process`: closes its pipes and forgets its bookkeeping, leaving it as a fresh record that can be started again.
//
// It first waits for the child to finish, without limit, so a child that is still running holds the caller here: call
// `kill_process` first for one that should stop. Always call it once per successful `create_process`, or the descriptors and
// the bookkeeping leak. It is safe on a record that never started.
// Sources: [@rubenbala/uppies, src/platform/platform_linux.jai:514], [@danieltan1517/orange-xiangqi, build.jai:225], [@nick-celestin-zizic/joogle, codex_view/src/draw_metrics.jai:562]
deinit :: (process: *Process) {
    close_pipe(*process.input);
    state := find_state(process);
    if state {
        if !state.ready {
            success := get_process_result(process, -1);
            if !success context.logger("process result collection failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        }

        close_fd(*state.control);
        close_fd(*state.result_fd);
        registry_acquire();
        previous: *Process_State;
        cursor := registry;

        while cursor && cursor != state {
            previous = cursor;
            cursor = cursor.next;
        }

        assert(cursor != null);
        if previous previous.next = state.next;
        else registry = state.next;

        registry_release();
        allocator := state.allocator;

        allocator.proc(.FREE, 0, size_of(Process_State), state, allocator.data);
    }

    close_pipe(*process.output);
    close_pipe(*process.error);
    process.pid = 0;
    #if OS == .MACOS close_fd(*process.kevent_queue);
}

// Closes one pipe of a process, for instance `process.input` so that a child reading its standard input sees the end of the file
// while its output can still be read. The pipe is marked at its end. Safe on a pipe that is already closed or never opened;
// `deinit` of the whole process closes the rest.
//
// ```jai,only(linux, macos)
// process: Process;
// assert(create_process(*process, "/bin/cat", capture_and_return_output = true));
// defer deinit(*process);
//
// _, written := write_to_process(*process, .[104, 105]);
// assert(written == 2);
// deinit(*process.input); // cat now sees the end of its input and finishes
//
// output: [16] u8;
// error: [16] u8;
// total := 0;
// for 0..199 {
//     ok, count, _ := read_from_process(*process, output, error, 50);
//     assert(ok);
//     total += count;
//     if process.output.eof break;
// }
//
// assert(total == 2 && process.output.eof);
// ```
// Sources: [@rubenbala/uppies, src/platform/platform_linux.jai:514], [@danieltan1517/orange-xiangqi, build.jai:225], [@nick-celestin-zizic/joogle, codex_view/src/draw_metrics.jai:562]
deinit :: (pipe: *Process.Pipe) {
    close_pipe(pipe);
}

#scope_module
cancel_or_report :: (process: *Process) {
    if kill_process(process) return;
    success, result := get_process_result(process, 0);
    if !success || result.type == .STILL_RUNNING
        context.logger("process cancellation request failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
}

close_pipe :: (pipe: *Process.Pipe) {
    close_fd(*pipe.handle);
    pipe.eof = true;
}

find_state :: (process: *Process) -> *Process_State {
    registry_acquire();
    defer registry_release();
    state := registry;
    while state {
        if state.process == process return state;
        state = state.next;
    }

    return null;
}

close_fd :: (fd: *s32) {
    registry_acquire();
    defer registry_release();

    if fd.* >= 0 {
        result := Posix_Api_Files.close(fd.*);
        fd.* = -1;
        if result != 0 context.logger("process descriptor close failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
    }
}

wait_child :: (pid: Posix_Api_Types.pid_t, status: *s32, flags: s32) -> Posix_Api_Types.pid_t #no_context {
    while true {
        result := Posix_Api_Process.waitpid(pid, status, flags);
        if result >= 0 || Posix_Api_Errno.errno() != Posix_Api_Errno.EINTR return result;
    }

    return -1;
}

#scope_file
Launch_Packet :: struct {
    pid: Posix_Api_Types.pid_t;
    error: s32;
}

Launch_Handles :: struct {
    input: [2] s32 = .[-1, -1];
    output: [2] s32 = .[-1, -1];
    error: [2] s32 = .[-1, -1];
    control: [2] s32 = .[-1, -1];
    launch: [2] s32 = .[-1, -1];
    result: [2] s32 = .[-1, -1];
}

registry: *Process_State;
registry_lock: s32;

registry_acquire :: () {
    acquired, old := compare_and_swap(*registry_lock, cast(s32) 0, cast(s32) 1);
    while !acquired acquired, old = compare_and_swap(*registry_lock, cast(s32) 0, cast(s32) 1);
}

registry_release :: () {
    success := compare_and_swap(*registry_lock, cast(s32) 1, cast(s32) 0);
    assert(success);
}

close_inherited_process_descriptors :: () #no_context {
    // Another supervisor must not retain this parent's older process controls
    // or stdin writers. The fork snapshot is taken under the registry lock.
    state := registry;
    while state {
        child_close(state.control);
        child_close(state.result_fd);
        child_close(state.process.input.handle);
        child_close(state.process.output.handle);
        child_close(state.process.error.handle);
        #if OS == .MACOS child_close(state.process.kevent_queue);
        state = state.next;
    }

    registry = null;
    registry_lock = 0;
}

new_pipe :: (pair: *[2] s32) -> bool {
    if Posix_Api_Files.pipe(pair) != 0 return false;
    return Posix_Api_Files.fcntl(pair.*[0], Posix_Api_Files.F_SETFD, Posix_Api_Files.FD_CLOEXEC) == 0 && Posix_Api_Files.fcntl(pair.*[1], Posix_Api_Files.F_SETFD, Posix_Api_Files.FD_CLOEXEC) == 0;
}

cleanup_handles :: (handles: *Launch_Handles) {
    for *fd: handles.input close_fd(fd);
    for *fd: handles.output close_fd(fd);
    for *fd: handles.error close_fd(fd);
    for *fd: handles.control close_fd(fd);
    for *fd: handles.launch close_fd(fd);
    for *fd: handles.result close_fd(fd);
}

make_nonblocking :: (fd: s32) -> bool {
    if fd < 0 return true;
    flags := Posix_Api_Files.fcntl(fd, Posix_Api_Files.F_GETFL);
    return flags >= 0 && Posix_Api_Files.fcntl(fd, Posix_Api_Files.F_SETFL, flags | Posix_Api_Files.O_NONBLOCK) == 0;
}

child_close :: (fd: s32) #no_context {
    if fd >= 0 && Posix_Api_Files.close(fd) != 0 Posix_Api_Files._exit(125);
}

read_exact :: (fd: s32, data: *void, count: s64) -> bool #no_context {
    cursor: s64;
    while cursor < count {
        got := Posix_Api_Files.read(fd, cast(*u8) data + cursor, cast(Posix_Api_Types.size_t) (count - cursor));
        if got < 0 {
            if Posix_Api_Errno.errno() == Posix_Api_Errno.EINTR continue;
            return false;
        }

        if got == 0 return false;

        cursor += got;
    }

    return true;
}

write_exact :: (fd: s32, data: *void, count: s64) -> bool #no_context {
    cursor: s64;
    while cursor < count {
        sent := Posix_Api_Files.write(fd, cast(*u8) data + cursor, cast(Posix_Api_Types.size_t) (count - cursor));
        if sent < 0 {
            if Posix_Api_Errno.errno() == Posix_Api_Errno.EINTR continue;
            return false;
        }

        if sent == 0 return false;

        cursor += sent;
    }

    return true;
}

send_and_exit :: (fd: s32, data: *void, bytes: s64, status: s32) #no_context {
    if !write_exact(fd, data, bytes) Posix_Api_Files._exit(125);
    Posix_Api_Files._exit(status);
}

exec_failure :: (fd: s32) #no_context {
    code := cast(s32) Posix_Api_Errno.errno();
    send_and_exit(fd, *code, 4, 127);
}

stop_child :: (child: Posix_Api_Types.pid_t, packet: *Result_Packet) #no_context {
    if Posix_Api_Signals.kill(child, Posix_Api_Signals.SIGKILL) != 0 && Posix_Api_Errno.errno() != Posix_Api_Errno.ESRCH packet.error = cast(s32) Posix_Api_Errno.errno();
    if wait_child(child, *packet.status, 0) != child packet.error = cast(s32) Posix_Api_Errno.errno();
}

execute :: (handles: Launch_Handles, error_fd: s32, argv: **u8, directory: *u8, change_directory: bool) #no_context {
    child_close(handles.control[0]);
    child_close(handles.launch[1]);
    child_close(handles.result[1]);
    if Posix_Api_Files.dup2(handles.input[0], 0) < 0 exec_failure(error_fd);
    if handles.output[1] >= 0 && Posix_Api_Files.dup2(handles.output[1], 1) < 0 exec_failure(error_fd);
    if handles.error[1] >= 0 && Posix_Api_Files.dup2(handles.error[1], 2) < 0 exec_failure(error_fd);
    if Posix_Api_Files.fcntl(0, Posix_Api_Files.F_SETFD, 0) != 0 exec_failure(error_fd);
    if handles.output[1] >= 0 && Posix_Api_Files.fcntl(1, Posix_Api_Files.F_SETFD, 0) != 0 exec_failure(error_fd);
    if handles.error[1] >= 0 && Posix_Api_Files.fcntl(2, Posix_Api_Files.F_SETFD, 0) != 0 exec_failure(error_fd);
    if handles.input[0] > 2 child_close(handles.input[0]);
    if handles.output[1] > 2 child_close(handles.output[1]);
    if handles.error[1] > 2 child_close(handles.error[1]);
    if change_directory && Posix_Api_Files.chdir(directory) != 0 exec_failure(error_fd);
    if Posix_Api_Files.execvp(argv[0], argv) >= 0 Posix_Api_Files._exit(125);

    exec_failure(error_fd);
}

supervise :: (handles: Launch_Handles, argv: **u8, directory: *u8, change_directory: bool, kill_on_parent_exit: bool) #no_context {
    errors: [2] s32 = .[-1, -1];
    report: Launch_Packet;

    if Posix_Api_Files.pipe(*errors) != 0 {
        report.error = cast(s32) Posix_Api_Errno.errno();
        send_and_exit(handles.launch[1], *report, size_of(Launch_Packet), 125);
    }

    if Posix_Api_Files.fcntl(errors[1], Posix_Api_Files.F_SETFD, Posix_Api_Files.FD_CLOEXEC) != 0 {
        report.error = cast(s32) Posix_Api_Errno.errno();
        send_and_exit(handles.launch[1], *report, size_of(Launch_Packet), 125);
    }

    child := Posix_Api_Files.fork();
    if child < 0 {
        report.error = cast(s32) Posix_Api_Errno.errno();
        send_and_exit(handles.launch[1], *report, size_of(Launch_Packet), 125);
    }

    if child == 0 {
        child_close(errors[0]);
        execute(handles, errors[1], argv, directory, change_directory);
        Posix_Api_Files._exit(127);
    }

    // Change only the supervisor's disposition, after forking the command.
    if c_signal(Posix_Api_Signals.SIGPIPE, cast(*void) 1) == cast(*void) cast(s64) -1 {
        report.error = cast(s32) Posix_Api_Errno.errno();
        packet: Result_Packet;

        stop_child(child, *packet);
        if packet.error != 0 report.error = packet.error;

        send_and_exit(handles.launch[1], *report, size_of(Launch_Packet), 125);
    }

    child_close(errors[1]);
    child_close(handles.input[0]);
    child_close(handles.output[1]);
    child_close(handles.error[1]);
    error_code: s32;
    count: s64;

    while count < 4 {
        got := Posix_Api_Files.read(errors[0], cast(*u8) *error_code + count, cast(Posix_Api_Types.size_t) (4 - count));
        if got < 0 {
            if Posix_Api_Errno.errno() == Posix_Api_Errno.EINTR continue;
            error_code = cast(s32) Posix_Api_Errno.errno();
            break;
        }

        if got == 0 break;

        count += got;
    }

    child_close(errors[0]);

    if error_code != 0 || count != 0 {
        report.error = error_code;
        if report.error == 0 report.error = Posix_Api_Errno.EIO;

        status: s32;
        if wait_child(child, *status, 0) != child report.error = cast(s32) Posix_Api_Errno.errno();

        send_and_exit(handles.launch[1], *report, size_of(Launch_Packet), 125);
    }

    report.pid = child;
    if !write_exact(handles.launch[1], *report, size_of(Launch_Packet)) {
        packet: Result_Packet;
        stop_child(child, *packet);
        Posix_Api_Files._exit(125);
    }

    child_close(handles.launch[1]);
    control := handles.control[0];

    // Poll the command's exit quickly at first so short commands finish promptly, then back off to 10 ms.
    nap: s32 = 1;

    while true {
        packet: Result_Packet;
        waited := wait_child(child, *packet.status, Posix_Api_Process.WNOHANG);

        if waited == child send_and_exit(handles.result[1], *packet, size_of(Result_Packet), 0);

        if waited < 0 {
            packet.error = cast(s32) Posix_Api_Errno.errno();
            send_and_exit(handles.result[1], *packet, size_of(Result_Packet), 125);
        }

        pollfd: Posix_Api_Poll.pollfd = .{ fd = control, events = cast(s16) (Posix_Api_Poll.POLLIN | Posix_Api_Poll.POLLHUP) };
        ready := Posix_Api_Poll.poll(*pollfd, 1, nap);

        if nap < 10 nap *= 2;
        if nap > 10 nap = 10;

        if ready < 0 {
            if Posix_Api_Errno.errno() == Posix_Api_Errno.EINTR continue;
            packet.error = cast(s32) Posix_Api_Errno.errno();
            stop_child(child, *packet);
            send_and_exit(handles.result[1], *packet, size_of(Result_Packet), 125);
        }

        if ready > 0 {
            command: u8;
            got := Posix_Api_Files.read(control, *command, 1);

            if got < 0 {
                if Posix_Api_Errno.errno() == Posix_Api_Errno.EINTR continue;
                packet.error = cast(s32) Posix_Api_Errno.errno();
            }

            if (got == 0 && kill_on_parent_exit) || (got == 1 && command == 1) || got < 0 {
                stop_child(child, *packet);
                send_and_exit(handles.result[1], *packet, size_of(Result_Packet), 0);
            }

            if got == 0 {
                child_close(control);
                control = -1;
            }
        }
    }
}

libc :: #system_library "libc"; @native(external)
c_signal :: (signal: s32, handler: *void) -> *void #foreign libc "signal";
