// test: only(.LINUX)
// Ours: a signal in the middle of a write to a program's input does not lose the rest of the data.
#import "Basic";
#import "POSIX";
P :: #import "Process";

signals: s32;

count_signal :: (signal: s32) #c_call {
    signals += 1;
}

main :: () {
    action: sigaction_t;
    action.sa_handler = count_signal;
    assert(sigaction(SIGUSR1, *action, null) == 0);

    process: P.Process;

    // More than a pipe holds, to a program that sends a signal while the write waits and only then reads.
    script := tprint("sleep 0.3; kill -USR1 %; sleep 0.2; head -c 300000 | wc -c", getpid());

    assert(P.create_process(*process, "/bin/sh", "-c", script, capture_and_return_output = true));
    defer P.deinit(*process);

    data := NewArray(300000, u8);

    defer array_free(data);

    ok, written := P.write_to_process(*process, data);

    assert(signals == 1);
    assert(ok && written == data.count, "% %", ok, written);

    output: [64] u8;
    errors: [64] u8;
    read_ok, count, _ := P.read_from_process(*process, output, errors, 5000);

    assert(read_ok && to_string(output.data, count) == "300000\n");
    print("ok\n");
}

//= stdout
//| ok
