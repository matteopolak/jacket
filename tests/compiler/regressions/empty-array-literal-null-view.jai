// `.[]` converted to a view has a null data pointer, so `if view.data free(view.data)` is safe.
// rules: ptr.17
#import "Basic";

empty :: () -> [] s64 {
    return .[];
}

program_result :: () -> s64 {
    v := empty();
    if v.count != 0 return 1;
    if v.data return 2;

    a := NewArray(0, s64);

    defer array_free(a);
    if a.data return 3;

    print("ok\n");

    return 0;
}

main :: () {
    exit(cast(s32) program_result());
}

#import "Basic";
