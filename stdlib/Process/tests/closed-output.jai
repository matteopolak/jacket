// test: only(.LINUX,.MACOS)
// Ours: a program that closes its output and runs on is waited for, not asked again and again.
#import "Basic";
#import "POSIX";
P :: #import "Process";

main :: () {
    before := clock();
    result, out, err, timed_out := P.run_command("/bin/sh", "-c", "printf hi; exec >&- 2>&-; sleep 1; exit 4", capture_and_return_output = true);
    spent := clock() - before;

    assert(!timed_out && result.type == .EXITED && result.exit_code == 4 && out == "hi");
    // The processor time of this program alone: a loop with no wait takes most of the second.
    assert(spent < CLOCKS_PER_SEC / 4, "spent %", spent);
    free(out);
    free(err);

    result, out, err, timed_out = P.run_command("/bin/sh", "-c", "exec >&- 2>&-; exec sleep 30", capture_and_return_output = true, timeout_ms = 200);
    assert(timed_out && result.type == .SIGNALED);
    free(out);
    free(err);

    print("ok\n");
}

//= stdout
//| ok
