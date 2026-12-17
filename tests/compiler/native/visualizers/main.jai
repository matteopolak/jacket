// Debugger visualizer fixture (crates/jaic-cli/tests/visualizers.rs, docs/targets/debugger-visualizers.md).
// The tests stop at the line marked `stop here` and print every local of `main`.
#import "Basic";
#import "Hash_Table";

Point :: struct {
    x: s32;
    y: s32;
}

Color :: enum {
    RED;
    GREEN;
    BLUE :: 7;
}

// Values 0, 1 and 2, as `Small` has: only the declaration says which one is a set of flags.
Step :: enum u8 {
    ZERO;
    ONE;
    TWO;
}

Small :: enum_flags u8 {
    NONE :: 0;
    A :: 1;
    B :: 2;
}

Mode :: enum u8 #specified {
    OFF :: 0;
    ON :: 4;
}

Access :: enum_flags u16 {
    READ :: 0x1;
    WRITE :: 0x2;
    EXEC :: 0x4;
}

main :: () {
    text := "hello";
    empty_text := "";
    quoted := "say \"hi\"\n";
    slice := slice_of(text);
    view: [] int = int.[10, 20, 30];
    empty_view: [] int;
    dynamic: [..] int;

    array_add(*dynamic, 5, 6);
    fixed: [3] s32 = .[1, 2, 3];
    names: [..] string;

    array_add(*names, "ab", "cde");
    points: [..] Point;

    array_add(*points, .{ 1, 2 });
    any_int: Any = 42;
    any_text: Any = text;
    point := Point.{ 3, 4 };
    any_point: Any = point;
    any_float: Any = 2.5;
    any_color: Any = Color.GREEN;
    any_access: Any = Access.READ | .WRITE;
    any_view: Any = view;
    color := Color.BLUE;
    unnamed_color := cast(Color) 5;
    step := cast(Step) 3;
    small := Small.A | .B;
    small_none := Small.NONE;
    mode := Mode.ON;
    access := Access.READ | .EXEC;
    no_access: Access;
    odd_access := cast(Access) 0x9;
    info_int := type_info(s32);
    info_point := type_info(Point);
    info_any: *Type_Info = type_info(Color);
    info_enum := cast(*Type_Info_Enum) type_info(Access);
    info_array := cast(*Type_Info_Array) type_info([..] string);
    info_pointer := cast(*Type_Info_Pointer) type_info(*Point);
    info_proc := cast(*Type_Info_Procedure) type_info(#type (int, string) -> bool);
    info_variant: *Type_Info_Variant;
    member: *Type_Info_Struct_Member;
    some_type: Type = [] string;
    table: Table(string, int);

    table_add(*table, "one", 1);
    table_add(*table, "two", 2);
    empty_table: Table(int, int);
    ids: Table(int, string);

    table_add(*ids, 7, "seven");
    builder: String_Builder;

    append(*builder, "built ");
    print_to_builder(*builder, "%", 17);
    empty_builder: String_Builder;
    long_builder: String_Builder;

    for 1..5000 append(*long_builder, "x");

    print("%\n", text.count); // stop here
    print("% % % % % % % % % % % % %\n", empty_text, quoted, slice, view, empty_view, dynamic, fixed, names, points, any_int, any_text, any_point, any_float);
    print("% % % % % % % % % % % % %\n", any_color, any_access, any_view, color, unnamed_color, step, small, small_none, mode, access, no_access, odd_access, some_type);
    print("% % % % % % % % %\n", info_int.type, info_point.type, info_any.type, info_enum.name, info_array.array_count, info_pointer.type, info_proc.type, info_variant, member);
    print("% % % % % %\n", table.count, empty_table.count, ids.count, builder_string_length(*builder), empty_builder.initialized, builder_string_length(*long_builder));
}

// A view of the first `count` bytes of `s`: its text is not followed by a zero byte.
slice_of :: (s: string, count := 3) -> string {
    result := s;
    result.count = count;
    return result;
}
// Ours: the debugger visualizers jaic generates
