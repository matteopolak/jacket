// Enum members from their names.

// The member of the enum `T` spelled `name`, and whether there is one. The match is exact, case included. `names`,
// when given, is another spelling of each member in declaration order, matched instead of the declared names; it must
// have one for every member. The comparisons are written out for `T` when the program compiles.
//
// ```jai
// Color :: enum {
//     RED;
//     GREEN;
// }
// color, found := enum_from_name(Color, "GREEN");
// assert(found && color == .GREEN);
//
// color, found = enum_from_name(Color, "green");
// assert(!found);
//
// color, found = enum_from_name(Color, "vert", .["rouge", "vert"]);
// assert(found && color == .GREEN);
// ```
enum_from_name :: ($T: Type, name: string, names: [] string = .[]) -> value: T, found: bool {
    #assert type_info(T).type == .ENUM "enum_from_name takes an enum type.";

    MEMBER_COUNT :: #run (cast(*Type_Info_Enum) type_info(T)).values.count;

    assert(names.count == 0 || names.count == MEMBER_COUNT, "enum_from_name got % names for the % members of %.", names.count, MEMBER_COUNT, T);

    #insert #run enum_from_name_code(T);
}

#scope_file

enum_from_name_code :: (T: Type) -> string {
    info := cast(*Type_Info_Enum) type_info(T);
    builder: String_Builder;
    builder.allocator = temp;

    // A member's name is an identifier, so it needs no escaping inside quotes.
    for info.values {
        print_to_builder(*builder, "if name == (ifx names.count then names[%] else \"%\") return cast,no_check(T) %, true;\n", it_index, info.names[it_index], it);
    }

    append(*builder, "return cast(T) 0, false;\n");

    return builder_to_string(*builder);
}
