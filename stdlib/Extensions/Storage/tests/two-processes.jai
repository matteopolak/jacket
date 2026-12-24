// Ours: two programs saving and deleting in one storage folder do not fail each other's saves.
// test: only(.LINUX, .MACOS, .WINDOWS, mode = .NATIVE) timeout(60)
#import "Basic";
P :: #import "Process";
S :: #import "System";
Storage :: #import "Extensions/Storage"(NAME = "storage-test-two-processes");

main :: () {
    arguments := get_command_line_arguments();

    if arguments.count > 1 {
        churn(arguments[1]);

        return;
    }

    // A folder left empty by a delete does not stand in the way of a save of its name.
    assert(Storage.save("left/behind/file", cast([] u8) "x") == .NONE);
    assert(Storage.delete("left/behind/file") == .NONE);
    assert(Storage.save("left", cast([] u8) "x") == .NONE);
    assert(Storage.delete("left") == .NONE);

    process: P.Process;

    assert(P.create_process(*process, S.get_path_of_running_executable(), "second", capture_and_return_output = false));
    defer P.deinit(*process);

    churn("first");

    ended, result := P.get_process_result(*process, 30000);

    assert(ended && result.type == .EXITED && result.exit_code == 0);
    print("ok\n");
}

// Saves and deletes a name of its own, alone in the folder and in a folder both programs use.
churn :: (who: string) {
    nested := tprint("shared/%", who);

    for 1..500 {
        for string.[who, nested] {
            error := Storage.save(it, cast([] u8) "x");

            assert(error == .NONE, "save % %: %", it, it_index, error);
            assert(Storage.delete(it) == .NONE);
        }
    }
}

//= stdout
//| ok
