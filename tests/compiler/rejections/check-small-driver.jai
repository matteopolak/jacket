#import "Compiler";
C :: #import "Check";

#run {
    workspace := compiler_create_workspace("Original C integer promotion check");
    options := get_build_options(workspace);
    options.output_type = .NO_OUTPUT;
    options.os_target = .WINDOWS;
    options.cpu_target = .X64;
    set_build_options(options, workspace);
    compiler_begin_intercept(workspace);
    add_build_file("check-small-input.jai", workspace);

    while true {
        message := compiler_wait_for_message();
        if !message break;
        C.do_error_checking(null, message);
        if message.kind == .COMPLETE break;
    }

    compiler_end_intercept(workspace);
}

main :: () {}
// Ours: the Check plugin of jaic
