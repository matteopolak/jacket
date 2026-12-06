// A float local takes the type its first use asks for, so a later use that needs a narrower type
// is rejected.
#import "Basic";

takes32 :: (v: float32) -> float32 {
    return v;
}

takes64 :: (v: float64) -> float64 {
    return v;
}

main :: () {
    x := 7.89012345;

    takes64(x);
    takes32(x);
}
