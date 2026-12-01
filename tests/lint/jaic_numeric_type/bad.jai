#import "Basic";

square :: (x: s128) -> u128 {
    return cast(u128) (x * x);
}

main :: () {
    third: float128 = 1;
    half: float16 = 0.5;
    print("% % %\n", square(-3), third / 3, half);
}
