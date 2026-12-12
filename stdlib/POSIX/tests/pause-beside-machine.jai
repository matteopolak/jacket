// test: only(.LINUX)
// `pause` is the spin-wait hint of Machine_X64: POSIX leaves the C library's `pause` out, so a program that imports both calls it unambiguously.
#import "Basic";
#import "POSIX";
#import "Machine_X64";

main :: () {
    for 1..4 pause();
    print("ok\n");
}
