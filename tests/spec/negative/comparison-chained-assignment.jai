// `=` is a statement, so assignments cannot be chained.
#import "Basic";

main :: () {
    a, b := 0, 0;
    a = b = 3;
    print("% %\n", a, b);
}
