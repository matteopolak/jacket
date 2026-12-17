#import "Basic";

// A hot loop: one hundred thousand iterations, one statement each.
count_up :: (limit: s64) -> s64 {
    total := 0;

    for i: 1..limit {
        total += i;
    }

    return total;
}

TOTAL :: #run count_up(100000);

main :: () {
    print("%\n", TOTAL);
}
