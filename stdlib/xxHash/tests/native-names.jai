// native_XXH32 and native_XXH64 hash a buffer: the published values for an empty input at seed 0.
#import "Basic";
#import "xxHash";

main :: () {
    empty: [0] u8;

    assert(native_XXH32(empty.data, xx empty.count, 0) == 0x02CC5D05);
    assert(native_XXH64(empty.data, xx empty.count, 0) == 0xEF46DB3751D8E999);
    print("ok\n");
}
