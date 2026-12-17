// The header of a polymorphic instance names the generic procedure it was made from.
#import "Basic";
C :: #import "Compiler";

#run {
    w := C.compiler_create_workspace("polymorph source");
    options := C.get_build_options(w);
    options.output_type = .NO_OUTPUT;
    C.set_build_options(options, w);
    C.add_build_string("twice :: (a: $T) -> T { return a + a; } plain :: (a: int) -> int { return a; } main :: () { x := twice(2); y := plain(1); }", w);
    C.compiler_begin_intercept(w);
    generic, ordinary := false, false;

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

                    if header.name == "twice" {
                        assert(header.polymorph_source_header != null);
                        assert(header.polymorph_source_header.name == "twice");
                        generic = true;
                    } else if header.name == "plain" {
                        assert(header.polymorph_source_header == null);
                        ordinary = true;
                    }
                }
            }
        }

        if message.kind == .COMPLETE {
            assert((cast(*C.Message_Complete) message).error_code == .NONE);
            break;
        }
    }

    assert(generic && ordinary);
    C.compiler_end_intercept(w);
}

main :: () {
    print("ok\n");
}

// Cites: [@jblow-stream-2021-09-16-value, 0:29:03], [@dbechrd/jai-assertive, module.jai:115], [@jblow-stream-2022-11-01-delivering-value-people, 0:07:15]
//= stdout
//| ok
//= stderr
