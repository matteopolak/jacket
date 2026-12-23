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
// An argument, folder or variable with a zero byte in it is refused, since the program would get it cut short there.
//
// A program the system cannot start gives `false`, after logging its name and the system's reason with the `.ERROR` flag.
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

    environment := child_environment();

    if !valid_overrides(environment) return false;

    if holds_zero_byte(args, working_directory, environment) {
        report_launch_failure(args[0], Posix_Api_Errno.EINVAL);
        return false;
    }

    handles: Launch_Handles;

    defer cleanup_handles(*handles);

    if !new_pipe(*handles.input) || (capture_and_return_output && (!new_pipe(*handles.output) || !new_pipe(*handles.error))) {
        report_launch_failure(args[0], Posix_Api_Errno.errno());
        return false;
    }

    argv: [..] *u8;

    defer {
        for arg: argv if arg free(arg);
        array_free(argv);
    }

    for arg: args array_add(*argv, to_c_string(arg));

    array_add(*argv, cast(*u8) null);
    directory := to_c_string(working_directory);

    defer free(directory);
    envp := merged_environment(environment);

    defer free_merged_environment(*envp);
    pid, code := spawn_child(handles, argv.data, envp.entries.data, directory, working_directory.count > 0);

    if code != 0 {
        report_launch_failure(args[0], cast(Posix_Api_Errno.OS_Error_Code) code);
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
    state.watched = kill_process_if_parent_exits && !#compile_time && register_watch(pid);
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
    #if OS == .MACOS || OS == .IOS close_fd(*process.kevent_queue);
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

// Logs why `program` could not be started, and leaves `code` as the error number for the caller.
report_launch_failure :: (program: string, code: Posix_Api_Errno.OS_Error_Code) {
    message := tprint("cannot run %: %\n", program, System.get_error_string(code));

    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
    Posix_Api_Set_Errno.set_errno(code);
}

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

// Tells the watcher of a program that has been collected that it need not kill it any more.
release_lifeline :: (state: *Process_State) {
    if !state.watched return;

    state.watched = false;
    text := tprint("- %\n", state.pid);

    protected_write(watcher_pipe, text.data, text.count);
}

// The inherited environment with `overrides` ("NAME=value") replacing or added to it, as the `envp` of a child. `entries` is null
// ended; the inherited entries are this program's own strings, and only `owned` are to be freed.
Merged_Environment :: struct {
    entries: [..] *u8;
    owned: [..] *u8;
}

// Whether every override has a name and an `=`, the shape `merged_environment` reads.
valid_overrides :: (overrides: [] string) -> bool {
    for overrides {
        if override_name_length(it) <= 0 return false;
    }

    return true;
}

// The length of the name in "NAME=value", `-1` when there is no `=`. A leading `=` makes the name empty.
override_name_length :: (override: string) -> s64 {
    for override {
        if it == #char "=" return it_index;
    }

    return -1;
}

// The "NAME" of "NAME=value".
name_of :: (override: string) -> string {
    name := override;
    name.count = override_name_length(override);

    return name;
}

merged_environment :: (overrides: [] string) -> Merged_Environment {
    merged: Merged_Environment;
    current := current_environment();
    index := 0;

    while current && current[index] {
        entry := current[index];
        index += 1;

        if !overrides.count || !is_overridden(entry, overrides) array_add(*merged.entries, entry);
    }

    for override, i: overrides {
        // The last of two with one name wins.
        later := false;
        name := name_of(override);

        for j: i + 1..overrides.count - 1 {
            if name_of(overrides[j]) == name later = true;
        }

        if later continue;

        text := to_c_string(override);

        array_add(*merged.owned, text);
        array_add(*merged.entries, text);
    }

    array_add(*merged.entries, cast(*u8) null);

    return merged;
}

free_merged_environment :: (merged: *Merged_Environment) {
    for merged.owned free(it);

    array_free(merged.owned);
    array_free(merged.entries);
}

// Whether the inherited "NAME=value" `entry` is replaced by one of `overrides`.
is_overridden :: (entry: *u8, overrides: [] string) -> bool {
    for override: overrides {
        length := override_name_length(override);
        same := true;

        for 0..length - 1 {
            if entry[it] != override[it] {
                same = false;
                break;
            }
        }

        if same && entry[length] == #char "=" return true;
    }

    return false;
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

// Neither end is passed on to a program started later, one that another thread starts meanwhile included. Linux makes
// the pipe that way. Elsewhere it is marked afterwards, so `spawn_lock` keeps this module's starts out between the two;
// a program that other code starts just then still gets the ends.
new_pipe :: (pair: *[2] s32) -> bool {
    #if OS == .LINUX {
        return Posix_Api_Files.pipe2(pair, Posix_Api_Files.O_CLOEXEC) == 0;
    } else {
        spawn_acquire();
        defer spawn_release();

        if Posix_Api_Files.pipe(pair) != 0 return false;

        return Posix_Api_Files.fcntl(pair.*[0], Posix_Api_Files.F_SETFD, Posix_Api_Files.FD_CLOEXEC) == 0 && Posix_Api_Files.fcntl(pair.*[1], Posix_Api_Files.F_SETFD, Posix_Api_Files.FD_CLOEXEC) == 0;
    }
}

// Held while a pipe is made and marked, and while a program is started, where the two are not one step.
spawn_lock: s32;

spawn_acquire :: () {
    #if OS != .LINUX {
        acquired, old := compare_and_swap(*spawn_lock, cast(s32) 0, cast(s32) 1);

        while !acquired acquired, old = compare_and_swap(*spawn_lock, cast(s32) 0, cast(s32) 1);
    }
}

spawn_release :: () {
    #if OS != .LINUX {
        released := compare_and_swap(*spawn_lock, cast(s32) 1, cast(s32) 0);

        assert(released);
    }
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

// The descriptor the watcher reads, in the watcher.
WATCHER_INPUT :: 3;

// Run by the watcher's shell, which has the read end of a pipe as descriptor 3. This program writes `+pid` to the pipe for every
// child it starts that must not outlive it, and `-pid` once it has collected the child's result. The shell keeps the ids that are
// registered. When the pipe closes with the program dead, it kills them all.
PARENT_WATCH :: "list=\" \"; while read op pid; do case $op in +) list=\"$list$pid \";; -) new=\" \"; for p in $list; do [ \"$p\" = \"$pid\" ] || new=\"$new$p \"; done; list=$new;; esac; done <&3; kill -9 $list 2>/dev/null";

// The write end of the pipe to the watcher, `-1` until the first child that needs one. Guarded by the registry lock.
watcher_pipe: s32 = -1;
watcher_failed: bool;

// Notes `pid` with the watcher, starting it when it is the first, and returns whether it is noted.
register_watch :: (pid: Posix_Api_Types.pid_t) -> bool {
    #if OS == .ANDROID {
        // Without `posix_spawn` there is no watcher: the child is only killed when this program ends through `exit`.
        return false;
    } else {
        registry_acquire();
        started := start_watcher();
        registry_release();

        if !started return false;
    }

    text := tprint("+ %\n", pid);
    sent, count := protected_write(watcher_pipe, text.data, text.count);

    return sent && count == text.count;
}

#if OS != .ANDROID {
    // Starts the shell that watches for this program's death, with the pipe it listens on and nothing else of this program's.
    // Returns once the shell runs: until then it holds the files this program has open. `posix_spawn` alone returns earlier under an
    // emulator that runs the child as a plain `fork`, so a second pipe, which closes when the shell replaces the copy, tells.
    start_watcher :: () -> bool {
        if watcher_pipe >= 0 return true;
        if watcher_failed return false;

        pair: [2] s32 = .[-1, -1];
        running: [2] s32 = .[-1, -1];
        actions: Posix_Api_Process.posix_spawn_file_actions_t;
        actions_ready := false;
        code: s32 = 1;
        pid: Posix_Api_Types.pid_t;

        if new_pipe(*pair) && new_pipe(*running) {
            // Where the read end already is descriptor 3, duplicating it onto itself would leave it closing on `exec`.
            moved := Posix_Api_Files.fcntl(pair[0], Posix_Api_Files.F_DUPFD_CLOEXEC, 10);

            if moved >= 0 {
                Posix_Api_Files.close(pair[0]);
                pair[0] = moved;
            }

            code = Posix_Api_Process.posix_spawn_file_actions_init(*actions);
            actions_ready = code == 0;
        }

        nothing := to_c_string("/dev/null");
        shell := to_c_string(WATCH_SHELL);
        flag := to_c_string("-c");
        script := to_c_string(PARENT_WATCH);
        argv: [4] *u8 = .[shell, flag, script, null];

        if code == 0 code = Posix_Api_Process.posix_spawn_file_actions_addopen(*actions, 0, nothing, Posix_Api_Files.O_RDWR, 0);
        if code == 0 code = Posix_Api_Process.posix_spawn_file_actions_addopen(*actions, 1, nothing, Posix_Api_Files.O_RDWR, 0);
        if code == 0 code = Posix_Api_Process.posix_spawn_file_actions_addopen(*actions, 2, nothing, Posix_Api_Files.O_RDWR, 0);
        if code == 0 code = Posix_Api_Process.posix_spawn_file_actions_adddup2(*actions, pair[0], WATCHER_INPUT);

        if code == 0 {
            spawn_acquire();
            code = Posix_Api_Process.posix_spawn(*pid, shell, *actions, null, argv.data, current_environment());
            spawn_release();
        }

        if actions_ready Posix_Api_Process.posix_spawn_file_actions_destroy(*actions);

        if running[1] >= 0 Posix_Api_Files.close(running[1]);

        if running[0] >= 0 {
            byte: u8;

            // Nothing is written: this ends when the last write end closes.
            while Posix_Api_Files.read(running[0], *byte, 1) < 0 && Posix_Api_Errno.errno() == Posix_Api_Errno.EINTR {}

            Posix_Api_Files.close(running[0]);
        }

        free(nothing);
        free(shell);
        free(flag);
        free(script);
        // Not close_fd: the registry lock is held.
        if pair[0] >= 0 Posix_Api_Files.close(pair[0]);

        if code != 0 {
            if pair[1] >= 0 Posix_Api_Files.close(pair[1]);

            watcher_failed = true;
            context.logger("process watcher could not be started\n", context.logger_data, Log_Info.{ common_flags = .ERROR });

            return false;
        }

        watcher_pipe = pair[1];

        return true;
    }
}

// The environment a child starts with when it is given none of its own: this program's own.
current_environment :: () -> **u8 {
    #if OS == .MACOS || OS == .IOS return c_environment_location().*;
    else return Posix_Api_Files.environ;
}

#if OS != .MACOS && OS != .IOS {
    // The program is started by a copy of this one that sets up its descriptors and replaces itself. The copy reports a failure to
    // start through a pipe that closes on `exec`, so `exec` working is the pipe closing with nothing in it. `posix_spawn` could not
    // say: it reports a failed `exec` through memory the child shares with its parent, which an emulator that runs the child as a
    // plain `fork` (qemu-user) does not share, and the NDK's headers for the lowest API level the library supports have none.
    spawn_by_copy :: (handles: Launch_Handles, argv: **u8, envp: **u8, directory: *u8, change_directory: bool) -> Posix_Api_Types.pid_t, s32 {
        report: [2] s32 = .[-1, -1];

        if !new_pipe(*report) return 0, cast(s32) Posix_Api_Errno.errno();

        spawn_acquire();

        pid := Posix_Api_Files.fork();

        // The copy does not use the lock.
        if pid != 0 spawn_release();

        if pid < 0 {
            code := cast(s32) Posix_Api_Errno.errno();

            Posix_Api_Files.close(report[0]);
            Posix_Api_Files.close(report[1]);

            return 0, code;
        }

        if pid == 0 {
            child_start(handles, report[1], argv, envp, directory, change_directory);
            Posix_Api_Files._exit(127);
        }

        Posix_Api_Files.close(report[1]);
        code: s32;
        count: s64;

        while count < 4 {
            got := Posix_Api_Files.read(report[0], cast(*u8) *code + count, cast(Posix_Api_Types.size_t) (4 - count));

            if got < 0 && Posix_Api_Errno.errno() == Posix_Api_Errno.EINTR continue;
            if got <= 0 break;

            count += got;
        }

        Posix_Api_Files.close(report[0]);

        if count == 0 return pid, 0;

        status: s32;

        wait_child(pid, *status, 0);

        if count < 4 || code == 0 code = cast(s32) Posix_Api_Errno.EIO;

        return 0, code;
    }

    // In the copy: the descriptors the program is given, its directory, and the program. Returns only when starting it failed, having
    // told the parent why.
    child_start :: (handles: Launch_Handles, report: s32, argv: **u8, envp: **u8, directory: *u8, change_directory: bool) #no_context {
        ok := become(handles.input[0], 0);

        if ok && handles.output[1] >= 0 ok = become(handles.output[1], 1);
        if ok && handles.error[1] >= 0 ok = become(handles.error[1], 2);
        if ok && change_directory ok = Posix_Api_Files.chdir(directory) == 0;

        if ok {
            Posix_Api_Files.environ = envp; // this copy of the program is the child's alone
            Posix_Api_Files.execvp(argv[0], argv);
        }

        code := cast(s32) Posix_Api_Errno.errno();

        Posix_Api_Files.write(report, *code, 4);
    }

    // Makes `fd` also descriptor `target`, open across `exec`. A descriptor that already is `target` closes on `exec` unless told not to.
    become :: (fd: s32, target: s32) -> bool #no_context {
        if fd == target return Posix_Api_Files.fcntl(fd, Posix_Api_Files.F_SETFD, 0) == 0;

        return Posix_Api_Files.dup2(fd, target) >= 0;
    }

}

#if OS != .ANDROID {
    // Starts the program with the pipes as its standard streams, in `directory` when asked, and returns its id and `0`, or `0` and
    // the error number. Nothing here runs in a copy of this program: the system starts the new program itself.
    spawn_by_system :: (handles: Launch_Handles, argv: **u8, envp: **u8, directory: *u8, change_directory: bool) -> Posix_Api_Types.pid_t, s32 {
        actions: Posix_Api_Process.posix_spawn_file_actions_t;
        code := Posix_Api_Process.posix_spawn_file_actions_init(*actions);

        if code != 0 return 0, code;

        defer Posix_Api_Process.posix_spawn_file_actions_destroy(*actions);

        code = Posix_Api_Process.posix_spawn_file_actions_adddup2(*actions, handles.input[0], 0);
        if code == 0 && handles.output[1] >= 0 code = Posix_Api_Process.posix_spawn_file_actions_adddup2(*actions, handles.output[1], 1);
        if code == 0 && handles.error[1] >= 0 code = Posix_Api_Process.posix_spawn_file_actions_adddup2(*actions, handles.error[1], 2);

        if code == 0 && change_directory code = Posix_Api_Process.posix_spawn_file_actions_addchdir_np(*actions, directory);

        if code != 0 return 0, code;

        pid: Posix_Api_Types.pid_t;

        spawn_acquire();
        code = Posix_Api_Process.posix_spawnp(*pid, argv[0], *actions, null, argv, envp);
        spawn_release();

        return pid, code;
    }
}

// Starts the program with the pipes as its standard streams, in `directory` when asked, and returns its id and `0`, or `0` and the
// error number. Compile-time code runs under an interpreter that answers `posix_spawn` and cannot make a copy of itself.
spawn_child :: (handles: Launch_Handles, argv: **u8, envp: **u8, directory: *u8, change_directory: bool) -> Posix_Api_Types.pid_t, s32 {
    #if OS == .MACOS || OS == .IOS return spawn_by_system(handles, argv, envp, directory, change_directory);
    else #if OS == .ANDROID return spawn_by_copy(handles, argv, envp, directory, change_directory);
    else {
        if #compile_time return spawn_by_system(handles, argv, envp, directory, change_directory);

        return spawn_by_copy(handles, argv, envp, directory, change_directory);
    }
}

#if OS == .MACOS || OS == .IOS {
    c_environment_location :: Posix_Api_Platform._NSGetEnviron;
}
