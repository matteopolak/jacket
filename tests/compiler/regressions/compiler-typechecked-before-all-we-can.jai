// Every body of the program's own sources that can be typechecked is reported once, before
// TYPECHECKED_ALL_WE_CAN: a metaprogram adds its code at that phase, so a body it sees later
// can no longer be changed in time. A procedure nothing calls is reported too.
#import "Basic";
#import "Compiler";

TARGET :: #string JAI
#import "Basic";
helper :: () { print("helper\n"); }
never_called :: () { print("never\n"); }
main :: () { helper(); }
JAI

#run {
    w := compiler_create_workspace("target");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(TARGET, w);

    settled := false;
    before: [3] int;
    after: [3] int;

    while true {
        message := compiler_wait_for_message();
        if message.kind == {
            case .TYPECHECKED;
                for group: (cast(*Message_Typechecked) message).procedure_bodies {
                    body := cast(*Code_Procedure_Body) group.expression;
                    name := body.header.name;
                    index := -1;

                    if name == "main" index = 0;
                    if name == "helper" index = 1;
                    if name == "never_called" index = 2;
                    if index < 0 continue;

                    if settled after[index] += 1;
                    else before[index] += 1;
                }
            case .PHASE;
                if (cast(*Message_Phase) message).phase == .TYPECHECKED_ALL_WE_CAN settled = true;
            case .COMPLETE;
                break;
        }
    }

    compiler_end_intercept(w);

    for 0..2 {
        assert(before[it] == 1);
        assert(after[it] == 0);
    }

    print("ok\n");
}

// test.interpreter_only: true
// Cites: [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 1:09:30], [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:31:34]
