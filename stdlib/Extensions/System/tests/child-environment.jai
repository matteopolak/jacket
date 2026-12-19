#import "Basic";
#import "String";
#import "Extensions/System";
#import "Extensions/Testing";

#if OS != .WASM {

    #if OS == .WINDOWS {
        SHELL :: "cmd.exe";
        SHELL_FLAG :: "/c";
        PATH_NAME :: "Path";
        // `set NAME` lists the variables whose names start with it, as `NAME=value` lines.
        SHOW_TEST_VARIABLES :: "set JAI_TEST_";
        SHOW_PATH :: "set Path";
    } else {
        SHELL :: "/bin/sh";
        SHELL_FLAG :: "-c";
        PATH_NAME :: "PATH";
        SHOW_TEST_VARIABLES :: "printf 'A=%s\\nB=%s\\n' \"$JAI_TEST_A\" \"$JAI_TEST_B\"";
        SHOW_PATH :: "printf '%s' \"$JAI_TEST_Case\"";
    }

    // The program sees the variables given to `run`: they add to the inherited ones, the last of two with one name wins, and
    // this program's own environment is not touched.
    child_sees_the_given_variables :: (t: *Test) {
        before := copy_string(environment_variable(PATH_NAME));

        defer free(before);

        result := run(SHELL, SHELL_FLAG, SHOW_TEST_VARIABLES, environment = .["JAI_TEST_A=one", "JAI_TEST_B=two", "JAI_TEST_B=three="]);

        defer free_run(*result);

        expect(succeeded(result), tprint("% %\n%", result.status, result.code, result.err));

        #if OS == .WINDOWS {
            expect(contains(result.out, "JAI_TEST_A=one"), result.out);
            expect(contains(result.out, "JAI_TEST_B=three="), result.out);
            expect(!contains(result.out, "two"), result.out);
        } else {
            expect_equal(result.out, "A=one\nB=three=\n");
        }

        expect(!has_environment_variable("JAI_TEST_A"));
        expect_equal(environment_variable(PATH_NAME), before);
    } @test

    // Names match without regard to case on Windows, so `Path` and `PATH` are one variable; elsewhere they are two.
    child_gets_one_variable_per_name :: (t: *Test) {
        #if OS == .WINDOWS {
            result := run(SHELL, SHELL_FLAG, SHOW_PATH, environment = .["PATH=C:\\jai-test-path"]);

            defer free_run(*result);
            expect(succeeded(result));

            matching := 0;

            lines := split(result.out, "\n");

            defer array_free(lines);

            for lines {
                line := trim(it);

                if begins_with(line, "PATH=") || begins_with(line, "Path=") || begins_with(line, "path=") {
                    matching += 1;
                    expect_equal(line, "PATH=C:\\jai-test-path");
                }
            }

            expect_equal(matching, 1);
        } else {
            result := run(SHELL, SHELL_FLAG, SHOW_PATH, environment = .["JAI_TEST_CASE=upper", "JAI_TEST_Case=mixed"]);

            defer free_run(*result);
            expect_equal(result.out, "mixed");
        }
    } @test

    malformed_entries_leave_the_program_not_started :: (t: *Test) {
        for entry: string.["NO_EQUALS", "=value", ""] {
            result := run(SHELL, environment = .[entry]);

            defer free_run(*result);
            expect(result.status == .NOT_STARTED, entry);
        }
    } @test

    start_process_passes_the_variables_too :: (t: *Test) {
        process: Process.Process;

        started := start_process(*process, SHELL, SHELL_FLAG, SHOW_TEST_VARIABLES, capture_and_return_output = true, environment = .["JAI_TEST_A=one"]);

        assert(started);
        defer Process.deinit(*process);

        output: [256] u8;
        errors: [256] u8;
        text: [..] u8;

        defer array_free(text);

        while !process.output.eof {
            ok, count, _ := Process.read_from_process(*process, output, errors, 5000);
            if !ok break;

            for 0..count - 1 array_add(*text, output[it]);
        }

        expect(contains(cast(string) text, "A=one") || contains(cast(string) text, "JAI_TEST_A=one"), cast(string) text);
        expect(!has_environment_variable("JAI_TEST_A"));
    } @test

    #scope_file
    Process :: #import "Process";
}
