// A TYPECHECKED message exports a polymorphic struct whose member is a pointer to an anonymous
// struct naming the struct's own parameter. The parameter is unbound while exporting, so the
// anonymous struct must not be made then: its layout would fail with an unknown identifier that a
// later compile-time run (which describes every type) reported against the whole program.
#import "Basic";
#import "Compiler";

FIRST :: #string JAI
Operation :: struct(User_Data: Type) {
    file: Handle(User_Data);
    user_data: User_Data;
}

Handle :: struct(User_Data: Type) {
    using internal: *struct {
        waiting: *Operation(User_Data);
        descriptor: s32;
    };
}
JAI

// Reads the type table in #modify, which describes every type made so far.
SECOND :: #string JAI
#import "Compiler";

Other :: struct(T: Type) #modify {
    table := get_type_table();
    return table.count > 0;
} {
    value: T;
}

use :: (anything: $K, other: *Other(s64)) { }

main :: () {
    n: s64;
    use(n, null);
}
JAI

#run {
    w := compiler_create_workspace("target");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(FIRST, w);

    added := false;

    while true {
        message := compiler_wait_for_message();
        if message.kind == {
            case .TYPECHECKED;
                typechecked := cast(*Message_Typechecked) message;
                for typechecked.declarations {
                    name := it.expression.name;
                }

            case .PHASE;
                phase := cast(*Message_Phase) message;

                if phase.phase == .TYPECHECKED_ALL_WE_CAN && !added {
                    added = true;
                    add_build_string(SECOND, w);
                }

            case .COMPLETE;
                assert((cast(*Message_Complete) message).error_code == .NONE);
                break;
        }
    }

    print("ok\n");
}

// test.interpreter_only: true
// Cites: [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:31:34], [@jblow-stream-2021-09-16-value, 0:29:03]
