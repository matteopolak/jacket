#import "Basic";
#import "Flat_Pool";

Posix :: #import "POSIX";

check :: () -> bool {
    bytes := cast(u64) 1 << 20;
    mapped := cast(*u8) Posix.mmap(null, bytes, Posix.PROT_READ | Posix.PROT_WRITE, Posix.MAP_PRIVATE | Posix.MAP_ANONYMOUS, -1, 0);

    assert(mapped != xx Posix.MAP_FAILED);
    mapped[bytes - 1] = 7;

    assert(Posix.mprotect(mapped, bytes, Posix.PROT_READ) == 0);
    assert(mapped[bytes - 1] == 7);
    assert(Posix.munmap(mapped, bytes) == 0);

    // The allocator reserves with `mmap` and commits with `mprotect`.
    pool: Flat_Pool;
    block := cast(*u8) get(*pool, 100_000);
    block[99_999] = 1;
    reset(*pool);
    fini(*pool);
    print("memory ok %\n", OS);

    return true;
}

#run check();

main :: () {
    check();
}
