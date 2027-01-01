// The header of a polymorphic procedure as written gives the parameters and results whose types
// it names without a `$` their types.
// Ours: such a type does not depend on what the procedure is instantiated with.
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
f :: (site: int, by: float = 28.5, x: $T) -> bool { return true; }
main :: () { f(1, x = "a"); }
JAI

check :: () {
    program := build_and_collect("template types", SOURCE);
    seen := false;

    for program.headers {
        header := it.expression;

        if header.name != "f" || !(header.procedure_flags & .POLYMORPHIC) continue;

        seen = true;
        assert(header.arguments[0].type == type_info(int));
        assert(header.arguments[1].type == type_info(float32));
        assert((cast(*Code_Literal) header.arguments[1].expression).type == type_info(float32));
        assert(header.returns[0].type == type_info(bool));
    }

    assert(seen, "the header as written was not listed");
}

#run check();

main :: () {}
