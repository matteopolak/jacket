// test: only(.LINUX,.MACOS)
// `pause` is the spin-wait hint of Machine_X64: POSIX leaves the C library's `pause` out, so a program that imports both calls it unambiguously.
#import "Basic";
#import "POSIX";
#import "Machine_X64";

main :: () {
    // POSIX still supplies the rest of the C library.
    assert(getpid() > 0);
    for 1..4 pause();
    print("ok\n");
}

// Ours: POSIX binding generated from the C library headers
//= stdout
//| ok
