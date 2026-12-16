#import "Basic";

add_to :: (target: *int, amount: int) #expand {
    target.* += amount;
}

main :: () {
    n := 1;
    add_to(*n);
    print("%\n", n);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "in call to `add_to`: missing argument for parameter `amount`"
