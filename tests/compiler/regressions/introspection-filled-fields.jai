// Members of syntax records that say something the program wrote: `#exists`'s second argument,
// a struct's constants, what a polymorph variable must implement and the `for_expansion` a
// loop names.
// Ours: docs/spec/extensions/metaprogram-extensions.md, "Record members".
#import "Basic";
#import "Compiler";
#import "String";
Print :: #import "Program_Print";

#load "support/introspection.jai";

SOURCE :: #string JAI
#import "Basic";
Named :: struct { name: string; }
Shape :: struct {
    SIDES :: 4;
    Corner :: struct {}
    width: int;
}
Plain :: struct { width: int; }
Bag :: struct { count: int; }
walk :: (bag: Bag, body: Code, flags: For_Flags) #expand {
    for i: 0..bag.count-1 {
        `it := i;
        `it_index := i;
        #insert body;
    }
}
based :: (x: $T/Named) {}
shaped :: (x: $T/interface Shape) {}
main :: () {
    here := #exists(Shape, Plain);
    bag := Bag.{2};
    for :walk bag print("%\n", it);
    s: Shape;
    shaped(s);
}
JAI

check :: () {
    program := build_and_collect("filled fields", SOURCE);
    seen := 0;

    for program.structs {
        s := cast(*Code_Struct) it.expression;

        if s.defined_type && s.defined_type.name == "Shape" {
            assert(s.constants_block != null);
            assert(s.constants_block.members.count == 2);
            assert((cast(*Code_Declaration) s.constants_block.members[0]).name == "SIDES");
            seen += 1;
        }

        if s.defined_type && s.defined_type.name == "Plain" {
            assert(s.constants_block == null);
            seen += 1;
        }
    }

    assert(seen == 2, "saw % structs", seen);

    required_of: [..] string;

    for program.headers {
        header := it.expression;

        if header.name != "based" && header.name != "shaped" continue;

        type := header.arguments[0].type_inst;
        assert(type.must_implement != null, "% has no must_implement", header.name);
        required := cast(*Code_Ident) type.must_implement;
        assert(required.name == ifx header.name == "based" then "Named" else "Shape");
        assert(((type.inst_flags & .INTERFACE) != 0) == (header.name == "shaped"));
        array_add_if_unique(*required_of, header.name);
    }

    assert(required_of.count == 2, "saw %", required_of);

    for program.bodies if it.expression.header.name == "main" {
        for it.subexpressions {
            if it.kind == .DIRECTIVE_EXISTS {
                exists := cast(*Code_Directive_Exists) it;
                assert(exists.sync_expression != null);
                assert(printed(it) == "#exists(Shape, Plain)", "%", printed(it));
                seen += 1;
            }

            if it.kind == .FOR {
                loop := cast(*Code_For) it;

                if !loop.want_replacement_for_expansion continue;

                assert((cast(*Code_Ident) loop.want_replacement_for_expansion).name == "walk");
                assert(begins_with(printed(it), "for :walk "), "%", printed(it));
                seen += 1;
            }
        }
    }

    assert(seen == 4, "saw % records", seen);
}

printed :: (node: *Code_Node) -> string {
    builder: String_Builder;
    assert(Print.print_expression(*builder, node));
    return builder_to_string(*builder);
}

#run check();

main :: () {}
