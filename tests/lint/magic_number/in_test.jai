#import "Basic";

checks :: (n: int) -> bool {
    return n * 37 > 8640;
} @test

plain :: (n: int) -> bool {
    return n * 41 > 8650;
}

main :: () {
    checks(1);
    plain(1);
}
