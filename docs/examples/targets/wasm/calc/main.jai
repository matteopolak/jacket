#import "Basic";
#import "calc";

main :: () {
    value, error := calculate("2 ^ 10 + 1", .[], .[],, allocator = temp);
    assert(!error);

    print("% with %-bit pointers\n", value, size_of(*void) * 8);
}
