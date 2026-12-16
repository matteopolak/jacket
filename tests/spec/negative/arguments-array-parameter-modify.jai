// A fixed-size array received as a parameter is read-only inside the procedure.
#import "Basic";

fill :: (values: [3] int) {
    values[0] = 1;
}

main :: () {
    items: [3] int;

    fill(items);
    print("%\n", items[0]);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "Can't assign to an immutable argument."
