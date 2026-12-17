#import "Basic";

total :: (n: s64) -> s64 {
    sum := 0;
    for i: 1..n {
        sum += i;
    }
    return sum;
}

TOTAL :: #run total(4);

main :: () {
    print("%\n", TOTAL);
}
