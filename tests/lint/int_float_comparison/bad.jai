#import "Basic";

count: s64 = 3;
limit: float32 = 2.5;

main :: () {
    print("%\n", count < limit);
    print("%\n", limit == count);
    n: u8 = 4;
    d: float64 = 4;

    if n != d print("different\n");
}
