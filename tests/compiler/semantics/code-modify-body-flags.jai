// A procedure body reports `ALREADY_MODIFIED` once `compiler_modify_procedure` has replaced its
// statements, and not before; a body nothing modified never reports it.
#import "Basic";
#import "Compiler";

#run {
    w := compiler_create_workspace("Body flags");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w, 0);
    add_build_string("touch :: (x: int) -> int { return x + 1; } other :: (x: int) -> int { return x + 2; } main :: () { assert(touch(8) == 9); assert(other(8) == 10); } #import \"Basic\";", w);

    touch_seen := false;
    touch_before: Procedure_Body_Flags;
    touch_after: Procedure_Body_Flags;
    other_flags: Procedure_Body_Flags;
    modified := false;

    while true {
        message := compiler_wait_for_message();

        assert(message != null);

        if message.kind == .TYPECHECKED for typed: (cast(*Message_Typechecked) message).procedure_bodies {
            body := typed.expression;

            if !body.enclosing_load || !body.enclosing_load.enclosing_import continue;
            if body.enclosing_load.enclosing_import.module_type != .MAIN_PROGRAM continue;

            if body.header.name == "other" other_flags = body.body_flags;

            if body.header.name == "touch" && !modified {
                touch_seen = true;
                touch_before = body.body_flags;
                compiler_modify_procedure(w, body);
                modified = true;
                touch_after = body.body_flags;
            }
        }

        if message.kind == .COMPLETE {
            assert((cast(*Message_Complete) message).error_code == .NONE);
            break;
        }
    }

    compiler_end_intercept(w);
    print("seen=% before=% after=% other=%\n", touch_seen, touch_before, touch_after, other_flags);
    assert(touch_seen);
    assert(touch_before & .ALREADY_MODIFIED == 0);
    assert(other_flags & .ALREADY_MODIFIED == 0);
    assert(touch_after & .ALREADY_MODIFIED != 0);
}

main :: () {}
