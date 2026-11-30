#import "Basic";

// LOUD and BUILT_WITH come from build.jai.
#placeholder LOUD;
#placeholder BUILT_WITH;

main :: () {
    #if LOUD print("HELLO!\n");
    else print("hello\n");
    print("built with: %\n", BUILT_WITH);
}
