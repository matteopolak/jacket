// TYPECHECKED reports a polymorphic procedure's body only through its instances, never the body of
// the procedure as written. Public code: yanchith/editor, modules/Profiler/metaprogram.jai:127
// ("we can't [instrument the original procedure], because the compiler does not send a message with
// its body"). Compile-time only.
#import "Basic";
#import "Compiler";

SOURCE :: #string JAI
pass :: (x: $T) -> T { return x; }
main :: () { a := pass(1); b := pass("two"); }
JAI

#run {
    w := compiler_create_workspace("polymorphic bodies");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(SOURCE, w);
    instances := 0;

    while true {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;
        if message.kind != .TYPECHECKED continue;

        tc := cast(*Message_Typechecked) message;
        for tc.procedure_bodies {
            h := it.expression.header;
            if h.name != "pass" continue;

            instances += 1;
        }
    }

    compiler_end_intercept(w);
    assert(instances == 2, "TYPECHECKED reported % bodies of `pass`, not its 2 instances", instances);
    print("ok\n");
}

// test.interpreter_only: true
// Cites: [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:31:34], [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:32:54]
