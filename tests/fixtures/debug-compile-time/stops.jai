#import "Basic";

square :: (n: s64) -> s64 {
    result := n * n;
    return result;
}

sum_squares :: (count: s64) -> s64 {
    total := 0;
    for 1..count {
        total += square(it);
    }
    return total;
}

TOTAL :: #run sum_squares(3);

main :: () {
    print("%\n", TOTAL);
}
