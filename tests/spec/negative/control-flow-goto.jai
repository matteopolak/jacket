// The language has no goto.
#import "Basic";

main :: () {
    goto done;
    print("skipped\n");
    done:
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `;` after statement, found `done`"
