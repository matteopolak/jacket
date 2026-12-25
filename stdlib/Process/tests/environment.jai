// test: only(.LINUX,.MACOS)
#import "Basic";
P :: #import "Process";
Environment :: #import "internal/process-environment";
Posix_Api_Errno :: #import "internal/bindings/posix/errno";

// The text the shell prints for what the child's environment holds.
show :: (script: string) -> string {
    result, out, err, timed := P.run_command("/bin/sh", "-c", script, capture_and_return_output = true, timeout_ms = 5000);

    defer free(err);

    assert(!timed && result.type == .EXITED && result.exit_code == 0);

    return out;
}

main :: () {
    // The variables given for the next start are added to the inherited ones, the last of two with one name wins, and one
    // with an inherited name replaces it. This program's own environment is not touched.
    pushed := Environment.swap_child_environment(.["JAI_PROCESS_A=one", "JAI_PROCESS_B=two", "JAI_PROCESS_B=three=", "PATH=/jai-process-test-path"]);
    out := show("printf '%s|%s|%s' \"$JAI_PROCESS_A\" \"$JAI_PROCESS_B\" \"$PATH\"");

    Environment.swap_child_environment(pushed);
    assert(out == "one|three=|/jai-process-test-path", out);
    free(out);

    // With nothing given the child gets this program's variables only.
    out = show("printf '%s' \"${JAI_PROCESS_A-unset}\"");
    assert(out == "unset", out);
    free(out);

    // An entry with no `=`, or with no name, is not a variable: the program is not started and nothing is left running.
    for bad: string.["NO_EQUALS_SIGN", "=value", ""] {
        process: P.Process;

        pushed = Environment.swap_child_environment(.[bad]);
        started := P.create_process(*process, "/bin/sh", "-c", "exit 0");

        Environment.swap_child_environment(pushed);
        assert(!started);
        assert(process.pid == 0);
    }

    // A working directory that is not there is reported like a missing program: the start fails with the error number.
    process: P.Process;

    assert(!P.create_process(*process, "/bin/sh", "-c", "exit 0", working_directory = "/jai-process-test-no-such-directory"));
    assert(Posix_Api_Errno.errno() == Posix_Api_Errno.ENOENT);
    assert(process.pid == 0);

    // A file that is not a program is refused as well, after the copy has set up its descriptors.
    assert(!P.create_process(*process, "/etc/hostname"));
    assert(process.pid == 0);

    // Text with a zero byte in it would reach the program cut short there: it is refused, wherever it stands.
    for string.["one\0two", "\0", "/bin/sh\0"] {
        assert(!P.create_process(*process, "/bin/sh", "-c", it));
        assert(Posix_Api_Errno.errno() == Posix_Api_Errno.EINVAL);
        assert(!P.create_process(*process, tprint("/bin/sh%", it), "-c", "exit 0"));
        assert(!P.create_process(*process, "/bin/sh", "-c", "exit 0", working_directory = tprint("/%", it)));

        pushed = Environment.swap_child_environment(.[tprint("NAME=%", it)]);
        started := P.create_process(*process, "/bin/sh", "-c", "exit 0");

        Environment.swap_child_environment(pushed);
        assert(!started && process.pid == 0);
    }

    print("ok\n");
}

// Ours: the variables of one child start, an invalid variable, and a start that fails after the child's descriptors are set up.
//= stdout
//| ok
