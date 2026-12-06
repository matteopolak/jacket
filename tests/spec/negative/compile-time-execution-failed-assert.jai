// A failed compile-time check is a compile error.
#import "Basic";

#assert 1 + 1 == 3;

main :: () {
    print("done\n");
}
