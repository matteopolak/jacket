// `,small` after a shift says that the count is known to fit. The result is that of a plain shift.
#import "Basic";

main :: () {
    a: u64 = 3;
    b := 4;
    x := a <<,small b;

    assert(x == 48);
    assert(x >>,small b == 3);
    x <<=,small 1;
    assert(x == 96);
    x >>=,small 5;
    assert(x == 3);
    print("ok\n");
}

// Cites: [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 2:09:02]
