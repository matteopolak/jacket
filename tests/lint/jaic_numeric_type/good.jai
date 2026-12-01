#import "Basic";

square :: (x: s64) -> u64 {
    return cast(u64) (x * x);
}

main :: () {
    third: float64 = 1;
    print("% % %\n", square(-3), third / 3, "u128 in a string");
}
