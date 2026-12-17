#import "Basic";

total :: (n: s64) -> s64 {
    sum := 0;
    for 1..n sum += it;
    return sum;
}

TOTAL :: #run total(4);

#run print("compile-time says %\n", TOTAL);

main :: () {
    print("%\n", TOTAL);
}
