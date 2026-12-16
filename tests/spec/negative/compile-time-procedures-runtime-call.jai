// A compiler routine called when the program runs stops it: the compiler is not there.
#import "Basic";

my_routine :: (x: int) -> int #compiler;

main :: () {
    print("%\n", my_routine(3));
}

// test.mode: "fault"
// test.exit_code: 1
// test.error_contains: "`my_routine` is a compiler primitive; it runs only at compile time"
