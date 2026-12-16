// A view borrows as a resizable array only by value: a pointer to a view is not a pointer to a
// resizable array, so nothing can grow the view in place.
#import "Basic";

main :: () {
    view: [] int = int.[1, 2, 3];
    array_add(*view, 4);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "array kind mismatch with [] s64"
// test.positive_baseline: "view-to-resizable"
