// Distinguish an explicit exit status from main's return and from a host trap.
#import "Basic";

main :: () {
    print("before exit 37\n");
    exit(37);
    print("ERROR: execution continued after exit 37\n");
}

//= stdout
//| before exit 37
//= stderr
//= exit 37
