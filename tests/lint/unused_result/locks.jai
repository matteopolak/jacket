// `Io.lock` takes a pointer, and its result still has to be read: it says whether the lock was taken.
Io :: #import "Extensions/Io";

mutex: Io.Fiber_Mutex;

ignored :: () {
    Io.lock(*mutex);
    Io.unlock(*mutex);
}

checked :: () {
    if Io.lock(*mutex) != .NONE return;

    Io.unlock(*mutex);
}

main :: () {
    Io.io_run(() {
        ignored();
        checked();
    });
}
