// test: only(.LINUX,.MACOS, mode = .NATIVE) timeout(30)
#import "Basic";
#import "System";
#import "File";
#import "String";
P :: #import "Process";
Extensions_System :: #import "Extensions/System";
Posix_Api_Signals :: #import "internal/bindings/posix/signals";
Posix_Api_Files :: #import "internal/bindings/posix/files";

WATCHED :: "process-crashed-many-watched.tmp";
FREE :: "process-crashed-many-free.tmp";

// Run with `parent`, this program starts three children that must not outlive it, one that may, and one that finishes and is
// collected, and is then killed. Run with no arguments, it starts that copy and checks which of the children are left.
main :: () {
    arguments := get_command_line_arguments();

    if arguments.count > 1 && arguments[1] == "parent" {
        processes: [5] P.Process;

        for 0..2 assert(P.create_process(*processes[it], "/bin/sh", "-c", tprint("echo $$ >> %; exec sleep 60", WATCHED)));

        assert(P.create_process(*processes[3], "/bin/sh", "-c", tprint("echo $$ >> %; exec sleep 60", FREE), kill_process_if_parent_exits = false));
        assert(P.create_process(*processes[4], "/bin/sh", "-c", "exit 0"));

        ok, result := P.get_process_result(*processes[4], 5000);

        assert(ok && result.type == .EXITED);

        for 0..499 {
            text, found := read_entire_file(WATCHED);

            if found && split(text, "\n").count >= 4 break;
            sleep_milliseconds(10);
        }

        Posix_Api_Signals.kill(Posix_Api_Files.getpid(), Posix_Api_Signals.SIGKILL);

        return;
    }

    file_delete(WATCHED);
    file_delete(FREE);
    // Under `--runner` the program is started by the runner, which `jacket test` names.
    command: [..] string;
    command.allocator = temp;

    for split(Extensions_System.environment_variable("JACKET_TEST_RUNNER"), "\n",, temp) if it.count array_add(*command, it);

    array_add(*command, get_path_of_running_executable(), "parent");
    result, _, _, timed_out := P.run_command(..command, timeout_ms = 10000);

    assert(!timed_out && result.type == .SIGNALED && result.signal == 9);

    pids: [..] s32;
    text, ok := read_entire_file(WATCHED);

    assert(ok);

    for split(trim(text), "\n") array_add(*pids, cast(s32) string_to_int(trim(it)));

    assert(pids.count == 3);
    text, ok = read_entire_file(FREE);
    assert(ok);
    free_pid := cast(s32) string_to_int(trim(text));

    for 0..99 {
        alive := 0;

        for pids if Posix_Api_Signals.kill(it, 0) == 0 alive += 1;
        if alive == 0 break;

        sleep_milliseconds(100);
    }

    for pids assert(Posix_Api_Signals.kill(it, 0) != 0, "a watched child outlived its parent");

    // The child that was not watched is left alone.
    left := Posix_Api_Signals.kill(free_pid, 0) == 0;

    Posix_Api_Signals.kill(free_pid, Posix_Api_Signals.SIGKILL);
    file_delete(WATCHED);
    file_delete(FREE);
    assert(left, "a child that is not watched was killed");
    print("ok\n");
}

// Ours: several watched children end with a killed parent, and one that is not watched does not.
//= stdout
//| ok
