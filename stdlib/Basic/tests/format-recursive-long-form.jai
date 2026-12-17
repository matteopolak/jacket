#import "Basic";

Inner :: struct {
    number: int;
    text: string;
}

Outer :: struct {
    inner: Inner;
    count: int;
}

main :: () {
    value := Outer.{ .{ 7, "x" }, 1 };

    outer := formatStruct(value, use_long_form_if_more_than_this_many_members = 0);

    assert(sprint("%", outer) == "{inner = {7, \"x\"}; count = 1; }");

    outer.recursive_long_form_depth = 1;
    assert(sprint("%", outer) == "{inner = {number = 7; text = \"x\"; }; count = 1; }");

    outer.recursive_long_form_depth = -1;
    assert(sprint("%", outer) == "{inner = {number = 7; text = \"x\"; }; count = 1; }");
    assert(context.print_style.default_format_struct.use_long_form_if_more_than_this_many_members == 5);
    assert(sprint("%", value) == "{{7, \"x\"}, 1}");

    print("ok\n");
}

// Cites: [@valigo-2025-02-22-jai-enterprise-opengl-can-we-actually, 2:12:21]
//= stdout
//| ok
//= stderr
