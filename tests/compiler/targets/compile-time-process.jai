// Ours: compile-time code of a target whose memory is not the host's starts a program and gets its output and exit code.
#import "Basic";
P :: #import "Process";

#run {
    result, out, err, timed := P.run_command("/bin/sh", "-c", "printf copper; printf blue >&2; exit 7", capture_and_return_output = true, timeout_ms = 5000);

    assert(!timed && result.type == .EXITED && result.exit_code == 7, "the program's end was not reported");
    assert(out == "copper" && err == "blue", "the program's output was not read");
};

main :: () {}
