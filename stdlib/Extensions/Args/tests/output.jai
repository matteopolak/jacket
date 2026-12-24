// test: only(.LINUX, reason = "needs /dev/full")
// test: skip_on(mode = .INTERP, reason = "the program runs itself again, and the interpreter leaves no executable to run")
// `write_output` when standard output does not take the text: a full disk, a reader that closed the
// pipe, and a write a signal interrupts. The program runs itself once for each, as the child whose
// standard output is replaced.

#import "Basic";
#import "POSIX";
#import "String";
P :: #import "Process";
System :: #import "Extensions/System";
Args :: #import "Extensions/Args";

// Alarms the interrupted write waits through before the handler makes room for it.
INTERRUPTIONS :: 3;

reader: s32;
alarms: int;
drained: int;

drain :: () #c_call {
    buffer: [4096] u8;

    while true {
        count := read(reader, buffer.data, buffer.count);

        if count <= 0 break;
        drained += count;
    }
}

on_alarm :: (signal: s32) #c_call {
    alarms += 1;

    if alarms >= INTERRUPTIONS drain();
}

replace_standard_output :: (fd: s32) {
    assert(fd >= 0 && dup2(fd, 1) == 1);
}

full_disk :: () {
    replace_standard_output(open("/dev/full", O_WRONLY));
    Args.write_output("lost\n");
}

closed_reader :: () {
    ends: [2] s32;

    signal(SIGPIPE, SIG_IGN);
    assert(pipe(*ends) == 0);
    close(ends[0]);
    replace_standard_output(ends[1]);
    Args.write_output("nobody reads this\n");
}

// Standard output is a full pipe, so the write blocks until a timer's signal interrupts it (EINTR).
// The handler empties the pipe after a few of those, and the whole text must then arrive.
interrupted :: () {
    ends: [2] s32;

    assert(pipe(*ends) == 0);
    reader = ends[0];
    assert(fcntl(ends[0], F_SETFL, O_NONBLOCK) == 0);
    assert(fcntl(ends[1], F_SETFL, O_NONBLOCK) == 0);

    filled := 0;
    block: [4096] u8;

    while true {
        count := write(ends[1], block.data, block.count);

        if count <= 0 break;
        filled += count;
    }

    assert(fcntl(ends[1], F_SETFL, cast(s32) 0) == 0);
    replace_standard_output(ends[1]);

    action: sigaction_t;

    action.sa_handler = on_alarm;
    // No SA_RESTART: the interrupted write returns to its caller.
    assert(sigaction(SIGALRM, *action, null) == 0);

    timer: itimerval;

    timer.it_interval.tv_usec = 10_000;
    timer.it_value.tv_usec = 10_000;
    assert(setitimer(ITIMER_REAL, *timer, null) == 0);

    text := alloc_string(1 << 20);

    memset(text.data, #char "x", text.count);
    Args.write_output(text);

    stopped: itimerval;

    assert(setitimer(ITIMER_REAL, *stopped, null) == 0);
    drain();
    assert(alarms >= INTERRUPTIONS, "the write was never interrupted");
    assert(drained == filled + text.count, "% of % bytes arrived", drained, filled + text.count);
}

run_child :: (program: string, mode: string, expected_code: s32, expected_error: string) {
    // Under `--runner` the program is started by the runner, which `jacket test` names.
    command: [..] string;
    command.allocator = temp;

    for split(System.environment_variable("JACKET_TEST_RUNNER"), "\n",, temp) if it.count array_add(*command, it);

    array_add(*command, program, mode);
    result, output, errors, timed := P.run_command(..command, capture_and_return_output = true);

    defer free(output);
    defer free(errors);
    assert(result.type == .EXITED && !timed && result.exit_code == expected_code, "%: exit % (%)\n%", mode, result.exit_code, result.type, errors);
    assert(errors == expected_error, "%: standard error was \"%\"", mode, errors);
}

main :: () {
    args := get_command_line_arguments();

    if args.count == 2 {
        if args[1] == {
            case "full"; full_disk();
            case "closed"; closed_reader();
            case "interrupted"; interrupted();
            case; assert(false, "unknown mode %", args[1]);
        }

        return;
    }

    run_child(args[0], "full", 2, "error: cannot write to standard output: No space left on device\n");
    run_child(args[0], "closed", 0, "");
    run_child(args[0], "interrupted", 0, "");
}

//= exit 0
