// A message listener exports every typechecked declaration, including a generic procedure whose
// parameter defaults to `#caller_location`; that default is not a use of the directive.
#import "Compiler";

#run {
    workspace := compiler_create_workspace("Generic caller location");
    options := get_build_options(workspace);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, workspace);
    compiler_begin_intercept(workspace);
    add_build_string("generic :: (value: $T, loc := #caller_location) {} main :: () { generic(1); }", workspace);

    while true {
        message := compiler_wait_for_message();
        if !message break;

        if message.kind == .TYPECHECKED {
            typechecked := cast(*Message_Typechecked) message;

            if !typechecked.declarations.count && !typechecked.procedure_headers.count continue;
        }

        if message.kind == .COMPLETE {
            if (cast(*Message_Complete) message).error_code != .NONE compiler_report("the generic procedure was rejected");
            break;
        }
    }

    compiler_end_intercept(workspace);
}

main :: () {}
// Cites: [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:31:34], [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:32:54]
