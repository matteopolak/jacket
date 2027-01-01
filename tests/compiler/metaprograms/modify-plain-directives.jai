// Ours: a procedure whose body has a directive with no record of its own (`#compile_time`, `#this`, `#place`) can be
// rewritten with `compiler_modify_procedure`, and still does the same.
#import "Basic";
#import "Compiler";

SOURCE :: #string END
#import "Basic";

plain_directives :: (n: int) -> int {
    Pair :: struct {
        a: s32;
        #place a;
        b: u32;
    }

    if #compile_time return 1;
    if n == 0 return size_of(Pair);

    return #this(n - 1);
}

RESULT :: #run plain_directives(3);

main :: () {
    assert(RESULT == 1);
    assert(plain_directives(3) == 4);
    print("same\n");
}
END

#run {
    w := compiler_create_workspace("Bodies with plain directives");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w, 0);
    add_build_string(SOURCE, w);
    modified := false;

    while true {
        event := compiler_wait_for_message();
        if !event break;

        if event.kind == .TYPECHECKED for tc: (cast(*Message_Typechecked) event).procedure_bodies {
            body := tc.expression;
            if !body || !body.header || body.header.name != "plain_directives" continue;
            // A modified body is delivered again.
            if body.body_flags & .ALREADY_MODIFIED continue;

            compiler_modify_procedure(w, body);
            modified = true;
        }

        if event.kind == .COMPLETE {
            assert((cast(*Message_Complete) event).error_code == .NONE);
            break;
        }
    }

    compiler_end_intercept(w);
    assert(modified);
}

main :: () {}
