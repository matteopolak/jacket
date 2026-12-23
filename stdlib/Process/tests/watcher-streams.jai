// test: only(.LINUX,.MACOS)
#import "Basic";
P :: #import "Process";

// On macOS `/bin/sh` replaces itself with bash, and the system may close the first one's streams a little later.
#if OS == .MACOS SHELL :: "/bin/bash";
else SHELL :: "/bin/sh";

// The shell that watches a child holds none of its streams once the child runs: a child that closes its input is seen to have done so
// at once, and its output ends with it.
main :: () {
    for 1..40 {
        process: P.Process;

        assert(P.create_process(*process, SHELL, "-c", "exec 0<&-; printf ready", capture_and_return_output = true));
        bytes: [64] u8;
        errors: [64] u8;
        success, count := P.read_from_process(*process, bytes, errors, 5000);

        assert(success && count == 5);
        data: [1] u8 = .[97];
        wrote, total := P.write_to_process(*process, data);

        assert(!wrote && total == 0);
        ok, result := P.get_process_result(*process, 5000);

        assert(ok && result.type == .EXITED && result.exit_code == 0);

        for 0..99 {
            if process.output.eof break;
            P.read_from_process(*process, bytes, errors, 50);
        }

        assert(process.output.eof);
        P.deinit(*process);
    }

    print("ok\n");
}

// Ours: the watcher of a child holds no stream of the child.
//= stdout
//| ok
