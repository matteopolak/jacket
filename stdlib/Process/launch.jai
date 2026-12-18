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

    argv: [..] *u8;

    defer {
        for arg: argv if arg free(arg);
        array_free(argv);
    }

    #if OS == .ANDROID {
        // Android's C library cannot change the directory of a spawned child, so a shell does it first.
        if working_directory.count > 0 {
            array_add(*argv, to_c_string("/system/bin/sh"));
            array_add(*argv, to_c_string("-c"));
            array_add(*argv, to_c_string("cd \"$0\" && exec \"$@\""));
            array_add(*argv, to_c_string(working_directory));
        }
    }

    for arg: args array_add(*argv, to_c_string(arg));

    if kill_process_if_parent_exits && !#compile_time {
        // The program starts through a shell that leaves a watcher behind (`PARENT_WATCH`), so the child ends even when this
        // program is killed without running its exit handlers.
        if !program_exists(args[0], working_directory) {
            Posix_Api_Set_Errno.set_errno(Posix_Api_Errno.ENOENT);
            return false;
        }

        watched: [..] *u8;

        array_add(*watched, to_c_string(WATCH_SHELL));
        array_add(*watched, to_c_string("-c"));
        array_add(*watched, to_c_string(PARENT_WATCH));
        array_add(*watched, to_c_string("sh"));
        array_add(*watched, to_c_string(tprint("%", Posix_Api_Files.getpid())));
        for arg: argv array_add(*watched, arg);

        array_free(argv);
        argv = watched;
    }

    array_add(*argv, cast(*u8) null);
    directory := to_c_string(working_directory);

    defer free(directory);
    pid, code := spawn_child(handles, argv.data, directory, working_directory.count > 0);

    if code != 0 {
        Posix_Api_Set_Errno.set_errno(cast(Posix_Api_Errno.OS_Error_Code) code);
        return false;
    }

    // The child holds its own copies of these ends now.
    close_fd(*handles.input[0]);
    close_fd(*handles.output[1]);
    close_fd(*handles.error[1]);

    state := cast(*Process_State) context.allocator.proc(.ALLOCATE, size_of(Process_State), 0, null, context.allocator.data);
    if !state {
        killed := Posix_Api_Signals.kill(pid, Posix_Api_Signals.SIGKILL);
        status: s32;
        waited := wait_child(pid, *status, 0);

        if killed != 0 || waited != pid context.logger("process cleanup after allocation failure failed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });

        return false;
    }

    state.* = .{};
    state.process = process;
    state.pid = pid;
    state.allocator = context.allocator;
    state.kill_at_exit = kill_process_if_parent_exits;
    process.pid = pid;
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
    if kill_process_if_parent_exits watch_for_exit();

    if capture_and_return_output && (!make_nonblocking(process.output.handle) || !make_nonblocking(process.error.handle)) {
        cancel_or_report(process);
        deinit(process);
        return false;
    }

    return true;
}

// Signals the child to die and returns whether the signal was sent: `false` for a process that is not running or whose result
// is already known. The child dies soon after, not instantly; collect it with `get_process_result`. On Unix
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

    return Posix_Api_Signals.kill(process.pid, Posix_Api_Signals.SIGKILL) == 0;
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
Launch_Handles :: struct {
    input: [2] s32 = .[-1, -1];
    output: [2] s32 = .[-1, -1];
    error: [2] s32 = .[-1, -1];
}

registry: *Process_State;
registry_lock: s32;
exit_watch_installed: bool;

registry_acquire :: () {
    acquired, old := compare_and_swap(*registry_lock, cast(s32) 0, cast(s32) 1);
    while !acquired acquired, old = compare_and_swap(*registry_lock, cast(s32) 0, cast(s32) 1);
}

registry_release :: () {
    success := compare_and_swap(*registry_lock, cast(s32) 1, cast(s32) 0);
    assert(success);
}

// Children started with `kill_process_if_parent_exits` are killed when the program ends through `exit` or by returning from
// `main`. Code that runs at compile time has no exit of its own to follow, so it installs nothing.
watch_for_exit :: () {
    if #compile_time return;

    registry_acquire();
    first := !exit_watch_installed;

    exit_watch_installed = true;
    registry_release();

    if first && Posix_Api_Stdlib.atexit(kill_watched_children) != 0 context.logger("process exit handler could not be installed\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
}

// Runs as the program ends, maybe with another thread inside the registry, so it only reads it. The `Process` records are not
// read: a program may have let them go out of scope.
kill_watched_children :: () #c_call {
    state := registry;

    while state {
        if state.kill_at_exit && !state.ready Posix_Api_Signals.kill(state.pid, Posix_Api_Signals.SIGKILL);
        state = state.next;
    }
}

new_pipe :: (pair: *[2] s32) -> bool {
    if Posix_Api_Files.pipe(pair) != 0 return false;
    return Posix_Api_Files.fcntl(pair.*[0], Posix_Api_Files.F_SETFD, Posix_Api_Files.FD_CLOEXEC) == 0 && Posix_Api_Files.fcntl(pair.*[1], Posix_Api_Files.F_SETFD, Posix_Api_Files.FD_CLOEXEC) == 0;
}

cleanup_handles :: (handles: *Launch_Handles) {
    for *fd: handles.input close_fd(fd);
    for *fd: handles.output close_fd(fd);
    for *fd: handles.error close_fd(fd);
}

make_nonblocking :: (fd: s32) -> bool {
    if fd < 0 return true;
    flags := Posix_Api_Files.fcntl(fd, Posix_Api_Files.F_GETFL);
    return flags >= 0 && Posix_Api_Files.fcntl(fd, Posix_Api_Files.F_SETFL, flags | Posix_Api_Files.O_NONBLOCK) == 0;
}

#if OS == .ANDROID WATCH_SHELL :: "/system/bin/sh";
else WATCH_SHELL :: "/bin/sh";

// Run by the shell as `sh -c`, with the watched process id as `$1` and the program after it. A background subshell polls: it kills
// the program (which takes over the shell's process id by `exec`) once `$1` is gone, and ends when the program does. It holds
// none of the program's streams.
PARENT_WATCH :: "parent=$1; shift; me=$$; (while kill -0 $me 2>/dev/null; do kill -0 $parent 2>/dev/null || { kill -9 $me; break; }; sleep 0.2; done) </dev/null >/dev/null 2>&1 & exec \"$@\"";

// Whether `name` is a program `posix_spawnp` would find: a path that can be run, or a file of `PATH` that can. A relative path
// starts in `directory` when there is one.
program_exists :: (name: string, directory: string) -> bool {
    if name.count == 0 return false;

    if name[0] == #char "/" return can_run(name);

    for name {
        if it == #char "/" {
            if directory.count > 0 return can_run(tprint("%/%", directory, name));
            return can_run(name);
        }
    }

    path := Posix_Api_Stdlib.getenv("PATH");
    if !path return false;

    rest := to_string(path);

    while true {
        end := rest.count;

        for rest {
            if it == #char ":" {
                end = it_index;
                break;
            }
        }

        folder := string.{ end, rest.data };
        if folder.count == 0 folder = ".";
        if can_run(tprint("%/%", folder, name)) return true;
        if end >= rest.count break;

        rest = string.{ rest.count - end - 1, rest.data + end + 1 };
    }

    return false;
}

can_run :: (path: string) -> bool {
    text := to_c_string(path);

    defer free(text);

    return Posix_Api_Files.access(text, Posix_Api_Files.X_OK) == 0;
}

// The environment the child starts with: this program's own.
current_environment :: () -> **u8 {
    #if OS == .MACOS return c_environment_location().*;
    else return Posix_Api_Files.environ;
}

// Starts the program with the pipes as its standard streams, in `directory` when asked, and returns its id and `0`, or `0` and
// the error number. Nothing here runs in a copy of this program: the system starts the new program itself.
spawn_child :: (handles: Launch_Handles, argv: **u8, directory: *u8, change_directory: bool) -> Posix_Api_Types.pid_t, s32 {
    actions: Posix_Api_Process.posix_spawn_file_actions_t;
    code := Posix_Api_Process.posix_spawn_file_actions_init(*actions);

    if code != 0 return 0, code;

    defer Posix_Api_Process.posix_spawn_file_actions_destroy(*actions);

    code = Posix_Api_Process.posix_spawn_file_actions_adddup2(*actions, handles.input[0], 0);
    if code == 0 && handles.output[1] >= 0 code = Posix_Api_Process.posix_spawn_file_actions_adddup2(*actions, handles.output[1], 1);
    if code == 0 && handles.error[1] >= 0 code = Posix_Api_Process.posix_spawn_file_actions_adddup2(*actions, handles.error[1], 2);

    #if OS != .ANDROID {
        if code == 0 && change_directory code = Posix_Api_Process.posix_spawn_file_actions_addchdir_np(*actions, directory);
    }

    if code != 0 return 0, code;

    pid: Posix_Api_Types.pid_t;

    code = Posix_Api_Process.posix_spawnp(*pid, argv[0], *actions, null, argv, current_environment());

    return pid, code;
}

#if OS == .MACOS {
    libc :: #library,system "c";
    c_environment_location :: () -> ***u8 #foreign libc "_NSGetEnviron";
}
