// A parameter that names a polymorphic struct without arguments (`b: *Box`) makes its procedure
// polymorphic also when a metaprogram adds the struct after the procedure was declared: the
// parameter waits for the name instead of being fixed as an ordinary type. The struct arrives with
// the first typechecked message.
#import "Basic";
#import "Compiler";

LATE :: #string JAI
Box :: struct($T: Type) { value: T; }
Stack :: struct($T: Type, N: int) {
    items: [N] T;
    count: int;
}
JAI

#run {
    w := compiler_create_workspace("target");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_file(tprint("%poly-struct-added-late-target/main.jai", #filepath), w);

    added := false;

    while true {
        message := compiler_wait_for_message();

        if message.workspace != w continue;

        if message.kind == {
            case .TYPECHECKED;
                if !added {
                    add_build_string(LATE, w);
                    added = true;
                }
            case .COMPLETE;
                assert((cast(*Message_Complete) message).error_code == .NONE);
                break;
        }
    }

    compiler_end_intercept(w);
    assert(added);
    print("ok\n");
}
// Cites: [@jblow-stream-2021-12-10-documenting-continued, 1:29:00], [@onelivesleft/jai-cookbook, compiling/generate_code_for_tags.jai:59]
