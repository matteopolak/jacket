// test: only(.LINUX,.MACOS)
// Ours: a program that ends in time is not a timeout when something it started keeps its output open.
#import "Basic";
P :: #import "Process";

main :: () {
    result, out, err, timed_out := P.run_command("/bin/sh", "-c", "sleep 2 & echo hi; echo oh >&2; exit 3", capture_and_return_output = true, timeout_ms = 300);

    assert(!timed_out && result.type == .EXITED && result.exit_code == 3);
    assert(out == "hi\n" && err == "oh\n");
    free(out);
    free(err);

    // Still a timeout when the program itself is the one that runs on.
    result, out, err, timed_out = P.run_command("/bin/sh", "-c", "echo hi; exec sleep 30", capture_and_return_output = true, timeout_ms = 300);
    assert(timed_out && result.type == .SIGNALED && out == "hi\n");
    free(out);
    free(err);

    // A writer left behind that never pauses does not keep the call from returning.
    result, out, err, timed_out = P.run_command("/bin/sh", "-c", "timeout 2 yes & echo hi", capture_and_return_output = true, timeout_ms = 300);
    assert(!timed_out && result.type == .EXITED && out.count > 0);
    free(out);
    free(err);
    print("ok\n");
}

//= stdout
//| ok
