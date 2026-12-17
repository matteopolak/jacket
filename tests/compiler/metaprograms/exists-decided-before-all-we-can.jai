// `#if #exists(name)` of a name the metaprogram never adds is decided false once nothing else
// can progress, before `TYPECHECKED_ALL_WE_CAN`: a body that depends on the answer is reported by
// then, and the metaprogram (which may insert final code at that phase) has seen it.
#import "Basic";
#import "Compiler";

TARGET :: #string JAI
#import "Basic";

#if #exists(never_added) {
    FLAG :: true;
} else {
    FLAG :: false;
}

depends_on_flag :: () -> s64 {
    #if FLAG {
        return 1;
    } else {
        return 2;
    }
}

main :: () {}
JAI

#run {
    w := compiler_create_workspace("target");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(TARGET, w);

    reported := false;
    reported_before_last_phase := false;

    while true {
        message := compiler_wait_for_message();

        if message.workspace != w continue;

        if message.kind == {
            case .TYPECHECKED;
                typechecked := cast(*Message_Typechecked) message;

                for typechecked.procedure_bodies {
                    if it.expression && it.expression.header && it.expression.header.name == "depends_on_flag" {
                        reported = true;
                    }
                }
            case .PHASE;
                phase := cast(*Message_Phase) message;

                if phase.phase == .TYPECHECKED_ALL_WE_CAN reported_before_last_phase = reported;
            case .COMPLETE;
                assert((cast(*Message_Complete) message).error_code == .NONE);
                break;
        }
    }

    compiler_end_intercept(w);
    assert(reported_before_last_phase);
    print("ok\n");
}
// Cites: [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 1:09:30], [@valigo-2026-06-16-power-simplicity-jai, 0:14:11]
