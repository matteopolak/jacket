#import "Basic";

init :: (window: int) -> success: bool #must {
    return window > 0;
}

main :: () {
    init(1);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "the result of `init` is marked #must and cannot be discarded"
