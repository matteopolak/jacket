// test: only(.LINUX,.MACOS)
// Ours: a program started during compilation gets its pipes and its exit code, and a missing one is reported.
#import "Basic";
P :: #import "Process";

start_during_compilation :: () {
    result, out, err, timed := P.run_command("/bin/sh", "-c", "printf copper; printf blue >&2; exit 7", capture_and_return_output = true, timeout_ms = 5000);

    assert(!timed && result.type == .EXITED && result.exit_code == 7);
    assert(out == "copper" && err == "blue");
    free(out);
    free(err);

    result, out, err, timed = P.run_command("/does-not-exist-compile-time-test", capture_and_return_output = true);
    assert(!timed && result.type == .FAILED_TO_LAUNCH);
}

#run,host start_during_compilation();

main :: () {
    start_during_compilation();
    print("ok\n");
}

//= stdout
//| ok
