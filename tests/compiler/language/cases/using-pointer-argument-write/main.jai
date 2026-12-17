#import "Basic";

Pool :: struct {
    current: s64;
}

Arena :: struct {
    pool: Pool;
}

Scratch :: struct {
    #as using arena: *Arena;
    start: s64;
}

rewind :: (using scratch: Scratch) {
    pool.current = start;
}

main :: () {
    arena: Arena;
    arena.pool.current = 9;
    rewind(.{ arena = *arena, start = 3 });
    assert(arena.pool.current == 3, "a member behind a pointer the argument holds can be written");
    print("ok\n");
}
// Cites: [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0, 2:55:38], [@reddit-2024-05-13-as-i-understand-it-keyword-using-l3tgvw9]
