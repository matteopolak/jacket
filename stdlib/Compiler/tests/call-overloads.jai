// A call of a name with several overloads lists them in `overloads`; any other call leaves it null.
#import "Basic";
C :: #import "Compiler";

#run {
    w := C.compiler_create_workspace("call overloads");
    options := C.get_build_options(w);
    options.output_type = .NO_OUTPUT;
    C.set_build_options(options, w);
    C.add_build_string("pick :: (a: int) -> int { return a; } pick :: (a: string) -> int { return a.count; } single :: (a: int) -> int { return a; } main :: () { x := pick(1); y := single(2); }", w);
    C.compiler_begin_intercept(w);
    picked, single := false, false;

    while true {
        message := C.compiler_wait_for_message();

        assert(message != null);

        if message.kind == .TYPECHECKED {
            typed := cast(*C.Message_Typechecked) message;
            for item: typed.procedure_bodies {
                if item.expression.header.name != "main" continue;

                for node: item.subexpressions {
                    if node.kind != .PROCEDURE_CALL continue;

                    call := cast(*C.Code_Procedure_Call) node;
                    header := cast(*C.Code_Procedure_Header) call.resolved_procedure_expression;

                    if header.name == "pick" {
                        assert(call.overloads != null && call.overloads.count == 2);
                        for call.overloads.* assert(it.kind == .PROCEDURE_HEADER);
                        picked = true;
                    } else if header.name == "single" {
                        assert(call.overloads == null);
                        single = true;
                    }
                }
            }
        }

        if message.kind == .COMPLETE {
            assert((cast(*C.Message_Complete) message).error_code == .NONE);
            break;
        }
    }

    assert(picked && single);
    C.compiler_end_intercept(w);
}

main :: () {
    print("ok\n");
}

// Cites: [@jblow-stream-2021-09-16-value, 0:29:03], [@dbechrd/jai-assertive, module.jai:115], [@jblow-stream-2022-11-01-delivering-value-people, 0:07:15]
//= stdout
//| ok
//= stderr
