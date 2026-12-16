#import "Basic";

// An error in inserted text names the line of the `#insert` that produced it.
main :: () {
    print("start\n");
    #insert "value : int = ;";
}

// test.mode: "check-fail"
// test.diagnostic_contains: "this text is produced by the `#insert` here"
