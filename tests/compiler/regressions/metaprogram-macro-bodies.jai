// `procedure_bodies` lists what was type checked: an instance of a polymorphic procedure, never a
// macro's body or a polymorphic procedure's own. Their headers still carry them.
#import "Basic";
#import "Compiler";

PROGRAM :: #string END
twice :: (x: int) -> int #expand { return x + x; }
same :: (x: $T) -> T { return x; }
plain :: () {}

main :: () { a := twice(1); b := same(a); plain(); }
END

#run {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("program");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(PROGRAM, w);

    // How often each of `twice`, `same` and `plain` is listed.
    bodies: [3] int;
    headers: [3] int;
    names := string.["twice", "same", "plain"];

    while true {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;
        if message.kind != .TYPECHECKED continue;

        typechecked := cast(*Message_Typechecked) message;

        for typechecked.procedure_bodies {
            name := (cast(*Code_Procedure_Body) it.expression).header.name;
            for names if it == name bodies[it_index] += 1;
        }

        for typechecked.procedure_headers {
            header := cast(*Code_Procedure_Header) it.expression;
            for names if it == header.name {
                assert(header.body_or_null != null, "% has no body", header.name);
                headers[it_index] += 1;
            }
        }
    }

    compiler_end_intercept(w);

    assert(bodies[0] == 0, "the macro's body is listed % times", bodies[0]);
    assert(bodies[1] == 1, "`same` has % bodies listed", bodies[1]);
    assert(bodies[2] == 1, "`plain` has % bodies listed", bodies[2]);
    assert(headers[0] && headers[1], "the headers of `twice` and `same`: %", headers);
}

main :: () {}

// test.interpreter_only: true
// Cites: [@jblow-stream-2023-10-11-gang-gang-ice-cream-so-good, 5:33:02]
