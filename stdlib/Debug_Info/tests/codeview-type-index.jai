#import "Basic";
#import "String";
D :: #import "Debug_Info";

logged: string;

capture :: (text: string, _data: *void, info: Log_Info) {
    logged = sprint("%%", logged, text);
}

main :: () {
    // One valid argument-list record (index 0x1000), then a record of unknown kind (index 0x1001).
    data := u8.[4, 0, 0, 0, 14, 0, 1, 0x12, 2, 0, 0, 0, 0x74, 0, 0, 0, 0x20, 0, 0, 0, 2, 0, 0xff, 0xff];

    push_context {
        context.logger = capture;
        ok, types := D.parse_codeview_types(data);

        assert(!ok && types.count == 0);
    }

    assert(contains(logged, "at 4097\n"));

    // Builtin records are shared, so lookups allocate nothing and always return the same record.
    first, first_ok := D.get_type(.{}, cast(D.Type_Id) 0x74);
    second, second_ok := D.get_type(.{}, cast(D.Type_Id) 0x74);

    assert(first_ok && second_ok && first == second);
    assert(first.kind == .BUILTIN && (cast(*D.Codeview_Builtin) first).id == cast(D.Type_Id) 0x74);
    other, other_ok := D.get_type(.{}, cast(D.Type_Id) 0x75);

    assert(other_ok && other != first && (cast(*D.Codeview_Builtin) other).id == cast(D.Type_Id) 0x75);
    print("ok\n");
}
