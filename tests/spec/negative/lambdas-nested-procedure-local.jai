#import "Basic";

main :: () {
    base := 5;

    add_base :: (x: int) -> int {
        return x + base;
    }

    print("%\n", add_base(1));
}
