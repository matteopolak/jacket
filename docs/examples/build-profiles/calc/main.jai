#import "Basic";
#import "calc";

main :: () {
    value, error := calculate("max(3, 4) ^ 2", .[], .[],, allocator = temp);

    if error {
        print("%\n", error);
    } else {
        print("%\n", value);
    }
}
