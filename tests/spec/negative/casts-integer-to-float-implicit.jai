// An integer variable is not turned into a float implicitly.
#import "Basic";

main :: () {
    count := 3;
    value: float = count;
    print("%\n", value);
}
