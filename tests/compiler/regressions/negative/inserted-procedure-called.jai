// The body of an inserted procedure is checked once something calls it.
#import "Basic";

#insert "update :: (value: int) { Missing_Buffer[0] = value; }\n";

main :: () {
    update(3);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `Missing_Buffer`"
// test.positive_baseline: "inserted-procedure-bodies-wait"
// Cites: [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 1:29:06], [@jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove, 1:42:13]
