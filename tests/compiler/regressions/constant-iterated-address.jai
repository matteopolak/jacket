// `for *` over an aggregate constant walks the constant's static storage: the `it` pointers are
// the same on every call and stay valid after the procedure returns.
#import "Basic";

LARGE :: s64.[10, 20, 30];

find :: (value: s64) -> *s64 {
    for *LARGE if it.* == value return it;
    return null;
}

// Overwrites the stack `find` returned from.
clobber :: () -> s64 {
    bytes: [1024] u8;

    memset(bytes.data, 122, bytes.count);
    total: s64;
    for bytes total += it;

    return total;
}

main :: () {
    twenty := find(20);
    thirty := find(30);

    assert(clobber() == 1024 * 122);
    print("% %\n", twenty.*, thirty.*);
    assert(twenty.* == 20 && thirty.* == 30);
    assert(twenty == find(20) && thirty == *LARGE[2]);
    print("ok\n");
}
