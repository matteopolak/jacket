// A float local whose uses ask for different types is a float64, so the float32 use needs a cast,
// whichever use comes first.
#import "Basic";

takes32 :: (v: float32) -> float32 {
    return v;
}

takes64 :: (v: float64) -> float64 {
    return v;
}

main :: () {
    x := 0.5;

    takes32(x);
    takes64(x);
}
