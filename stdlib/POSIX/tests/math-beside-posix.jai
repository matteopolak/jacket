// test: only(.LINUX,.MACOS)
// A program that imports `POSIX` and `Math` calls their shared math functions without naming one of them: the
// bindings leave out the C library's `sin`, `sqrt` and the rest that `Math` defines.
#import "Basic";
#import "Math";
#import "POSIX";

main :: () {
    assert(getpid() > 0);
    assert(abs(sin(0.0)) < 0.000001);
    assert(sqrt(16.0) == 4.0);
    assert(floor(2.5) == 2.0 && ceil(2.5) == 3.0);
    assert(pow(2.0, 10.0) == 1024.0);
    print("ok\n");
}

// Ours: POSIX binding generated from the C library headers
//= stdout
//| ok
