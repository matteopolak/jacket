// test: only(.LINUX,.MACOS)
// `os_run_command` is `run_command` that returns whether the program ran to its end, then its exit code and its output.
#import "Basic";
P :: #import "Process";

main :: () {
    success, exit_code, out, err := P.os_run_command("/bin/sh", "-c", "printf copper; printf blue >&2; exit 7", capture_and_return_output = true);

    assert(success && exit_code == 7);
    assert(out == "copper" && err == "blue");
    free(out);
    free(err);

    success, exit_code, out, err = P.os_run_command("/bin/sh", "-c", "exit 0");
    assert(success && exit_code == 0);

    success, exit_code, out, err = P.os_run_command("/does-not-exist-portable-test");
    assert(!success);

    success, exit_code, out, err = P.os_run_command("/bin/sleep", "2", timeout_ms = 25);
    assert(!success);
    print("ok\n");
}

// Cites: [@kevinw/jai-shooter, first.jai:80], [@corruptmemory/jai-wayland, first.jai:355]
//= stdout
//| ok
