// Ours: Windows starts no program in a working folder past 258 characters.
// test: only(.WINDOWS)
#import "Basic";
#import "String";
#import "File";
#import "Extensions/Testing";
P :: #import "Process";

logged: string;

remember :: (message: string, data: *void, info: Log_Info) {
    logged = copy_string(message);
}

a_working_folder_past_the_limit_of_windows_is_refused_with_the_reason :: (t: *Test) {
    folder := temp_dir(t);

    while folder.count <= 270 {
        folder = tprint("%/a-folder-with-a-rather-long-name", folder);
        require(make_directory_if_it_does_not_exist(folder));
    }

    defer free(logged);

    keeping := context;
    keeping.logger = remember;

    push_context keeping {
        result := P.run_command("cmd.exe", "/c", "exit 0", working_directory = folder);
        expect_equal(result.type, .FAILED_TO_LAUNCH);
    }

    expect(contains(logged, "longer than 258 characters"), "the log says why: %", logged);
} @test
