// `Code_Cast.cast_flags` say which of the three forms a cast is written in.
// Ours: the flag for each written form, as `Code_Cast.Cast_Flags` names them.
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
main :: () {
    a := 1;
    prefix := cast(u8) a;
    call := cast(u8, a);
    postfix := a.(u8);
}
JAI

check :: () {
    program := build_and_collect("cast forms", SOURCE);
    body := body_named(program, "main");

    form :: (body: Typechecked(Code_Procedure_Body), name: string) -> u32 {
        cast_node := cast(*Code_Cast) local_named(body, name).expression;

        assert(cast_node.kind == .CAST);
        return cast(u32) cast_node.cast_flags & 0x1800;
    }

    assert(form(body, "prefix") == 0);
    assert(form(body, "call") == 0x800);
    assert(form(body, "postfix") == 0x1000);
}

#run check();

main :: () {}
