// native_XXH64 hashes a buffer: the published value for an empty input at seed 0.
#import "Basic";
#import "xxHash";

main :: () {
    empty: [0] u8;

    assert(native_XXH64(empty.data, xx empty.count, 0) == 0xEF46DB3751D8E999);
    print("ok\n");
}
