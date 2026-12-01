#import "Basic";

count: s64 = 3;
limit: float32 = 2.5;

main :: () {
    print("%\n", cast(float32) count < limit);
    print("%\n", count < 4);
    print("%\n", limit < 2.0);
    print("%\n", count == 3);
    x: float32 = 1.5;

    print("%\n", x + count);
}
