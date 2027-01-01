#import "Basic";
#import "POSIX";

check :: () -> bool {
    request, remaining: timespec;
    request.tv_nsec = 1_000_000;
    remaining.tv_sec = 7;
    remaining.tv_nsec = 9;

    // What is left of a sleep is written only when a signal cuts it short.
    assert(nanosleep(*request, *remaining) == 0, "nanosleep");
    assert(remaining.tv_sec == 7 && remaining.tv_nsec == 9, "remaining % %", remaining.tv_sec, remaining.tv_nsec);
    print("sleep ok %\n", OS);

    return true;
}

#run check();

main :: () {
    check();
}
