#import "Basic";
#import "calc";

main :: () {
    _, error := calculate("depth * 2", .[], .[],, allocator = temp);
    reset_temporary_storage();
    print("%\n", error);
}
