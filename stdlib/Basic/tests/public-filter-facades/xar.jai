#import "Basic";
#import "Xar";
X :: #import "Xar";
Again :: #import "Xar";

main :: () {
    values: Xar(s64, 1, 4);

    defer xar_reset(*values);
    pointer := xar_add(*values, cast(s64) 17);

    xar_add(*values, cast(s64) 23);
    assert(values.count == 2 && values.chunks[0] == pointer && pointer.* == 17);
    assert(type_info(X.Xar(s64, 1, 4)) == type_info(Again.Xar(s64, 1, 4)));
    for *value, index: values if index == 1 value.* = 31;
    for value, index: values if index == 1 assert(value == 31);

    print("ok\n");
}

//= stdout
//| ok
//= stderr
