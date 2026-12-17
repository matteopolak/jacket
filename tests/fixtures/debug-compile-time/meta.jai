#import "Basic";
#import "Compiler";

seen := 0;

handle :: (message: *Message) -> s64 {
    count := seen + 1;
    seen = count;
    return count;
}

#run {
    child := compiler_create_workspace("child");
    options := get_build_options(child);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, child);
    compiler_begin_intercept(child);
    add_build_string("answer :: #run compute(); compute :: () -> s64 { value := 6 * 7; return value; } main :: () {}", child);

    while true {
        message := compiler_wait_for_message();
        total := handle(message);

        if message.kind == .COMPLETE break;
    }

    compiler_end_intercept(child);
}

main :: () {}
