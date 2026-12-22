#scope_module

// The node types `dump` knows. A new node type goes here.
NODE_TYPES :: Type.[Number_Node, Binary_Node, Call_Node];

#insert #run dump_procedure();

// Writes `dump`, with one case for each type in NODE_TYPES.
dump_procedure :: () -> string {
    builder: String_Builder;

    append(*builder, "dump :: (node: *Node, depth := 0) {\n    if #complete node.kind == {\n");
    for NODE_TYPES print_to_builder(*builder, "        case %1.KIND; dump_members(cast(*%1) node, depth);\n", it);
    append(*builder, "    }\n}\n");

    return builder_to_string(*builder);
}

// Prints each member of a node, with the nodes it points to below it.
dump_members :: (node: *$T, depth: int) {
    print("%\n", T);

    for member: type_info(T).members {
        if member.flags & .CONSTANT continue; // KIND

        type := cast(Type) member.type;
        if type == Node || array_find(member.notes, "NoDump") continue;

        address := (cast(*u8) node) + member.offset_in_bytes;

        for 0..depth print("  ");
        print("%:%", member.name, ifx type == [] *Node then "" else " ");

        if type == *Node {
            dump((cast(**Node) address).*, depth + 1);
        } else if type == [] *Node {
            print("\n");
            for (cast(*[] *Node) address).* {
                for 0..depth print("  ");
                print("- ");
                dump(it, depth + 2);
            }
        } else {
            print("%\n", Any.{ member.type, address });
        }
    }
}
