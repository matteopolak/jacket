#import "Basic";

double :: (args: [] float64) -> float64 {
    return args[0] * 2;
} @builtin

main :: () {
    print("%\n", double(.[21]));
}
