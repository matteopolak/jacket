#import "Basic";

// Both come from build.jai.
#placeholder SQUARES;
#placeholder GREETING;

main :: () {
    print("%\n", GREETING);
    print("squares: %\n", SQUARES);
}
