#import "Basic";
R :: #import "internal/runtime/crash-report";
P :: #import "POSIX";

main :: () {
    R.install_crash_report();
    R.install_crash_report();
    assert(P.raise(P.SIGSEGV) == 0);
    assert(false, "fatal signal unexpectedly returned");
}
