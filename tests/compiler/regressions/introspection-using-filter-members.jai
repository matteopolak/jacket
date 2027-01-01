// A struct gets only the members that its `using` filter lets through.
// Cites: [@evocn/graphics, modules/ctags/module.jai:208]
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
Base :: struct { id: int; tag: int; }
Only :: struct { using,only(id) base: Base; }
Except :: struct { using,except(tag) base: Base; }
main :: () { only: Only; except: Except; only.id = except.id; }
JAI

check :: () {
    program := build_and_collect("using filter members", SOURCE);

    for string.["Only", "Except"] {
        record := struct_named(program, it);

        for record.block.members {
            member := cast(*Code_Declaration) it;

            assert(member.name != "tag", "`%` is listed with the member `tag`, which its filter leaves out", record.defined_type.name);
        }
    }
}

#run check();

main :: () {}
