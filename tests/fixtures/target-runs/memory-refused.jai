#import "Basic";

Posix :: #import "POSIX";

check :: () -> bool {
    mapped := Posix.mmap(null, 0, Posix.PROT_READ, Posix.MAP_PRIVATE | Posix.MAP_ANONYMOUS, -1, 0);

    assert(mapped == Posix.MAP_FAILED, "a mapping of nothing");
    assert(Posix.errno() == Posix.EINVAL, "errno %", Posix.errno());
    print("memory refused %\n", OS);

    return true;
}

#run check();

main :: () {
    check();
}
