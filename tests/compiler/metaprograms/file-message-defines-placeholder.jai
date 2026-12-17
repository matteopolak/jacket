// A metaprogram gets the `FILE` message of a source after it is parsed and before its
// compile-time code runs, so what it adds in answer (here the value of a `#placeholder`) is seen
// by that code: "file message" is printed before "run".
#import "Basic";
#import "Compiler";
#import "String";

#run {
    w := compiler_create_workspace("target");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file(tprint("%file-message-target/main.jai", #filepath), w);

    answered := false;

    while true {
        message := compiler_wait_for_message();

        if message.workspace != w continue;

        if message.kind == {
            case .FILE;
                file_message := cast(*Message_File) message;

                if !answered && contains(file_message.fully_pathed_filename, "file-message-target/main.jai") {
                    print("file message\n");
                    add_build_string("CONFIGURED :: true;\n", w);
                    answered = true;
                }
            case .COMPLETE;
                assert((cast(*Message_Complete) message).error_code == .NONE);
                break;
        }
    }

    compiler_end_intercept(w);
    assert(answered);
    print("ok\n");
}
// Cites: [@jblow-clips-2026-09-17-jonathan-blow-running-code-compile-time, 0:16:20], [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 1:42:15]
