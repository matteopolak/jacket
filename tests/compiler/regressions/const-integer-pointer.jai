#import "Basic";

HANDLE_LIKE :: cast(*void) 32512;
INVALID_LIKE :: cast(*void) -1;

main :: () {
    assert(cast(u64) HANDLE_LIKE == 32512);
    assert(cast(s64) INVALID_LIKE == -1);
}
// Cites: [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:18:53], [@jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship, 7:39:24]
