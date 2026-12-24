// test: only(.LINUX, .MACOS, .WINDOWS, mode = .NATIVE) timeout(60)
// Standard input: lines piped in by a parent arrive whole, without their terminators, and end with the pipe.
#import "Basic";
F :: #import "Extensions/File";
P :: #import "Process";
S :: #import "System";
Extensions_System :: #import "Extensions/System";
#import "String";

main :: () {
    arguments := get_command_line_arguments();

    if arguments.count > 1 && arguments[1] == "child" {
        child();

        return;
    }

    process: P.Process;
    // Under `--runner` the program is started by the runner, which `jacket test` names.
    command: [..] string;
    command.allocator = temp;

    for split(Extensions_System.environment_variable("JACKET_TEST_RUNNER"), "\n",, temp) if it.count array_add(*command, it);

    array_add(*command, S.get_path_of_running_executable(), "child");
    assert(P.create_process(*process, ..command, capture_and_return_output = true));
    defer P.deinit(*process);

    sent := "first\r\nzwei äöü ✓\n\nlast without newline";
    bytes: [] u8;
    bytes.data = sent.data;
    bytes.count = sent.count;

    wrote, total := P.write_to_process(*process, bytes);

    assert(wrote && total == sent.count);
    P.deinit(*process.input);

    output: String_Builder;
    buffer: [256] u8;
    errors: [256] u8;

    while !process.output.eof || !process.error.eof {
        ok, count, error_count := P.read_from_process(*process, buffer, errors, 10000);

        // Nothing is a fine answer when only one pipe ended; the test's timeout bounds the loop.
        assert(ok);
        append(*output, buffer.data, count);
        write_string(to_string(errors.data, error_count), true);
    }

    ended, result := P.get_process_result(*process, 10000);

    assert(ended && result.type == .EXITED && result.exit_code == 0);

    text := builder_to_string(*output);

    assert(text == "<first><zwei äöü ✓><><last without newline>end\n", "%", text);
    print("ok\n");
}

child :: () {
    input, failure := F.standard_input();

    assert(!F.failed(failure), "%", F.describe(failure));
    assert(F.is_open(input));

    _, seek_failure := F.seek(*input, 0, .START);

    assert(seek_failure.error == .UNSUPPORTED);
    assert(F.write_string(*input, "x").error == .INVALID);

    while true {
        line, ok := F.read_line(*input, *failure);

        if !ok break;

        print("<%>", line);
    }

    assert(!F.failed(failure), "%", F.describe(failure));
    assert(!F.failed(F.close(*input)) && !F.is_open(input));

    // The closed stream is gone; the program's standard input is not.
    again, _ := F.standard_input();
    byte: [1] u8;
    count, read_failure := F.read(*again, byte);

    assert(count == 0 && !F.failed(read_failure), "%", F.describe(read_failure));
    print("end\n");
}

//= stdout
//| ok
