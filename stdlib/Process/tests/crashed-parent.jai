// test: only(.LINUX,.MACOS, mode = .NATIVE) timeout(30)
#import "Basic";
#import "System";
#import "File";
#import "String";
#import "File_Utilities";
P :: #import "Process";
Extensions_System :: #import "Extensions/System";
Posix_Api_Signals :: #import "internal/bindings/posix/signals";
Posix_Api_Files :: #import "internal/bindings/posix/files";

MARKER :: "process-crashed-parent-pid.tmp";

// Run with `parent` as its argument, this program starts a long-running child and is then killed without a chance to clean up.
// Run with no arguments, it starts that copy of itself, waits for it to die, and checks the child died with it.
main :: () {
    arguments := get_command_line_arguments();

    if arguments.count > 1 && arguments[1] == "parent" {
        process: P.Process;

        assert(P.create_process(*process, "/bin/sh", "-c", tprint("echo $$ > %.part; mv %.part %; exec sleep 60", MARKER, MARKER, MARKER)));

        for 0..499 {
            if file_exists(MARKER) break;
            sleep_milliseconds(10);
        }

        Posix_Api_Signals.kill(Posix_Api_Files.getpid(), Posix_Api_Signals.SIGKILL);

        return;
    }

    file_delete(MARKER);
    // Under `--runner` the program is started by the runner, which `jacket test` names.
    command: [..] string;
    command.allocator = temp;

    for split(Extensions_System.environment_variable("JACKET_TEST_RUNNER"), "\n",, temp) if it.count array_add(*command, it);

    array_add(*command, get_path_of_running_executable(), "parent");
    result, _, _, timed_out := P.run_command(..command, timeout_ms = 10000);

    assert(!timed_out && result.type == .SIGNALED && result.signal == 9);

    text, ok := read_entire_file(MARKER);

    assert(ok);
    pid := cast(s32) string_to_int(trim(text));

    assert(pid > 1);

    gone := false;

    for 0..99 {
        if Posix_Api_Signals.kill(pid, 0) != 0 {
            gone = true;
            break;
        }

        sleep_milliseconds(100);
    }

    file_delete(MARKER);
    assert(gone, "the child outlived its killed parent");
    print("ok\n");
}

// Ours: a child started with kill_process_if_parent_exits ends when its parent is killed.
//= stdout
//| ok
