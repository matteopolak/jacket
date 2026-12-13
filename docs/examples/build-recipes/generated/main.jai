#import "Basic";

// Both come from build.jai.
#placeholder SQUARES;
#placeholder BUILT_ON;

main :: () {
    print("built on %\n", BUILT_ON);
    print("squares: %\n", SQUARES);
}
