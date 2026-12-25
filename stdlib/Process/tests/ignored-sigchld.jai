// test: only(.LINUX,.MACOS) timeout(60)
// Ours: in a program that ignores SIGCHLD the system discards a child's status; `run_command` still returns, with the
// output and an empty result.
#import "Basic";
#import "POSIX";
P :: #import "Process";

main :: () {
    ignore: sigaction_t;

    ignore.sa_handler = xx SIG_IGN;

    assert(sigaction(SIGCHLD, *ignore, null) == 0);

    result, out, err, _ := P.run_command("/bin/sh", "-c", "printf copper; exit 3", capture_and_return_output = true, timeout_ms = 20000);

    assert(out == "copper", "%", out);
    assert(result.type == .UNSTARTED, "%", result.type);
    free(out);
    free(err);

    result, _, _, _ = P.run_command("/bin/sh", "-c", "exit 3");
    assert(result.type == .UNSTARTED, "%", result.type);
    print("ok\n");
}

//= stdout
//| ok
