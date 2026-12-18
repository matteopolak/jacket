// test: only(.LINUX,.MACOS)
#import "Basic";
P :: #import "Process";

main :: () {
    // The child starts in the directory it is given and sees this program's environment.
    result, out, err, timed := P.run_command("/bin/sh", "-c", "pwd -P; printf '%s' \"$PATH\" | wc -c", working_directory = "/", capture_and_return_output = true, timeout_ms = 5000);

    assert(!timed && result.type == .EXITED && result.exit_code == 0);
    assert(out.count > 2 && out[0] == #char "/" && out[1] == #char "\n");
    assert(out[2] != #char "0");
    free(out);
    free(err);

    // A program the system cannot find is reported by the call that starts it, with the error number left behind.
    process: P.Process;

    assert(!P.create_process(*process, "/jai-process-test-no-such-program"));
    assert(Posix_Api_Errno.errno() == Posix_Api_Errno.ENOENT);
    assert(!P.create_process(*process, "jai-process-test-no-such-program"));
    print("ok\n");
}

Posix_Api_Errno :: #import "internal/bindings/posix/errno";

// Ours: working directory and launch failure of a spawned child.
//= stdout
//| ok
