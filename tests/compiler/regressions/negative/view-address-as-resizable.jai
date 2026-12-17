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
// Cites: [@tsoding-daily-2021-05-23-when-ui-library-bad-offline-stream, 0:15:26], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 2:12:30]
