// The header of an instance holds the constants it was made for.
// Ours: from the report that `size(1)` and `size(3)` cannot be told apart.
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
size :: ($N: int) { x := N; }
named :: ($name: string, $on: bool) {}
typed :: (value: $T) {}
main :: () {
    size(1);
    size(3);
    named("a", true);
    typed(1.5);
}
JAI

// `name=value` for each declaration of the block.
constants :: (header: *Code_Procedure_Header) -> string {
    builder: String_Builder;

    if header.constants_block {
        for header.constants_block.members {
            declaration := cast(*Code_Declaration) it;
            if declaration.expression && declaration.expression.kind == .TYPE_INSTANTIATION {
                bound := (cast(*Code_Type_Instantiation) declaration.expression).result;

                print_to_builder(*builder, "%=%;", declaration.name, type_text(bound));
                continue;
            }

            value := cast(*Code_Literal) declaration.expression;

            print_to_builder(*builder, "%=", declaration.name);

            if !value {
                print_to_builder(*builder, "?;");
            } else if value.value_type == {
                case .STRING;
                    print_to_builder(*builder, "%;", value._string);
                case;
                    print_to_builder(*builder, "%;", value._s64);
            }
        }
    }

    return builder_to_string(*builder);
}

check :: () {
    program := build_and_collect("constants block", SOURCE);
    body := body_named(program, "main");
    seen: [..] string;

    for nodes_of_kind(body, .PROCEDURE_CALL) {
        call := cast(*Code_Procedure_Call) it;

        array_add(*seen, constants(cast(*Code_Procedure_Header) call.resolved_procedure_expression));
    }

    wanted := string.["N=1;", "N=3;", "name=a;on=1;", "T=float32;"];

    assert(seen.count == wanted.count, "calls: %", seen);

    for wanted assert(seen[it_index] == it, "the constants are `%`, expected `%`", seen[it_index], it);

    // `N` in the body of an instance is the declaration of its constants block.
    resolved := 0;

    for program.bodies {
        for it.subexpressions {
            if it.kind != .IDENT continue;

            ident := cast(*Code_Ident) it;

            if ident.name != "N" continue;

            assert(!!ident.resolved_declaration.expression, "`N` resolves to a declaration with no value");
            resolved += 1;
        }
    }

    assert(resolved > 0, "no use of `N` was reported");
}

#run check();

main :: () {}
