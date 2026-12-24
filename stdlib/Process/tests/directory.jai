// test: only(.LINUX,.MACOS)
#import "Basic";
P :: #import "Process";
#import "String";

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

    // The failure is logged with the program and the system's reason, and the error number survives the logger.
    logged := false;
    previous := context.logger;

    context.logger = (message: string, data: *void, info: Log_Info) {
        found_name := contains(message, "/jai-process-test-no-such-program");
        found_reason := contains(message, "No such file or directory");

        if found_name && found_reason && (info.common_flags & .ERROR) != 0 {
            flag := cast(*bool) data;
            flag.* = true;
        }

        access("/".data, 12345); // Leaves another error number behind.
    };

    context.logger_data = *logged;

    assert(!P.create_process(*process, "/jai-process-test-no-such-program"));

    code := Posix_Api_Errno.errno();

    context.logger = previous;

    assert(logged, "the failed start was not logged");
    assert(code == Posix_Api_Errno.ENOENT, "%", code);
    print("ok\n");
}

Posix_Api_Errno :: #import "internal/bindings/posix/errno";

libc :: #library,system "c";
access :: (path: *u8, mode: s32) -> s32 #foreign libc;

// Ours: working directory and launch failure of a spawned child.
//= stdout
//| ok
