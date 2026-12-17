// test: skip_on(.WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)")
#import "Basic";
#import "Thread";
#import "Atomics";

flag: s32;

main :: () {
    old := atomic_swap(*flag, 1);
    assert(old == 0);
    assert(atomic_read(*flag) == 1);
    print("ok\n");
}

// Cites: [@arjenwitteveen/jai-midi, platforms/linux.jai:122], [@gmoshkin/log_viewer, main.jai:2119]
//= stdout
//| ok
