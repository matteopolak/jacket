#import "Basic";

sometimes :: (x: int) -> int {
    if x > 0 {
        return 1;
    }
}

main :: () {
    sometimes(1);
}
