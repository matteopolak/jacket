#import "Basic";
M :: #import "Memory"(with_candidates = true, with_unwraps = true);

main :: () {
    source: [160] u8;
    target: [160] u8;

    for *byte, i: source byte.* = cast(u8) i;

    M.copy_1_u64(target.data, source.data, 160);
    assert(target[159] == 159);
    print("ok\n");
}

// Cites: [@raphael-luba-2026-06-17-jai-compiler-bug-smashing-party, 2:46:31]
//= stdout
//| ok
