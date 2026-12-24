// test: skip_on(.WASM, reason = "needs processes, which wasm does not have")
// Ours: two programs run at compile time by one compiler process, each with its own globals, can capture at the same time.
#import "Basic";
#import "Compiler";
P :: #import "Process";

#if OS == .WINDOWS {
    SHELL :: "cmd.exe";
    RUN :: "/c";
} else {
    SHELL :: "/bin/sh";
    RUN :: "-c";
}

capture_while_another_program_captures :: () {
    held: P.Process;

    assert(P.create_process(*held, SHELL, RUN, "exit 0", capture_and_return_output = true));
    defer P.deinit(*held);

    workspace := compiler_create_workspace("the other program");
    options := get_build_options(workspace);

    options.output_type = .NO_OUTPUT;
    set_build_options(options, workspace);
    compiler_begin_intercept(workspace);
    add_build_string(sprint("#import \"Basic\";\nP :: #import \"Process\";\n#run,host assert(P.run_command(\"%\", \"%\", \"exit 0\", capture_and_return_output = true).type == .EXITED);\nmain :: () {}\n", SHELL, RUN), workspace);

    while true {
        message := compiler_wait_for_message();

        if message.kind != .COMPLETE continue;

        assert((cast(*Message_Complete) message).error_code == .NONE, "the other program could not capture");
        break;
    }

    compiler_end_intercept(workspace);
}

#run,host capture_while_another_program_captures();

main :: () {
    print("ok\n");
}

//= stdout
//| ok
