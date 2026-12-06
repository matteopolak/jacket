#import "Basic";

from_c :: () #c_call {
    print("%\n", context.allocator);
}

main :: () {
    from_c();
}
