#import "Basic";
A :: #import "Atomics";

// Module-level 64-bit variables are 8-aligned on every target, including 32-bit x86 and ARM,
// where the ABI alone would give a 64-bit integer 4-byte alignment.
signed_counter: s64 = 1;
unsigned_counter: u64 = 1;

main :: () {
    assert((cast(u64) cast(*void) *signed_counter) % 8 == 0);
    assert((cast(u64) cast(*void) *unsigned_counter) % 8 == 0);

    changed, old := compare_and_swap(*signed_counter, cast(s64) 1, cast(s64) 2);

    assert(changed && old == 1 && signed_counter == 2);
    assert(A.atomic_add(*unsigned_counter, 5) == 1 && unsigned_counter == 6);
    print("ok\n");
}

// Cites: [@jblow-2019-04-07-compiler-programming-rant-polymorphic-intrinsics, 1:58:41]
//= stdout
//| ok
