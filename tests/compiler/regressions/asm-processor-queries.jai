// test: only(.X64, reason = "x86-64 `#asm`")
// Ours: the two instructions the standard library asks the processor about itself with. A build
// of only these needs no other code generator, and every backend gives the same answers.
#import "Basic";

// The highest leaf, and the processor's maker as three words of text.
maker :: () -> (highest: u32, name: [3] u32) {
    a, b, c, d: u32;

    #asm { cpuid a, b, c, d; }
    name: [3] u32;
    name[0] = b;
    name[1] = d;
    name[2] = c;

    return a, name;
}

// Into 64-bit variables, which `cpuid` fills the low half of and clears the rest.
widened :: () -> (u64, u64) {
    a: u64 = 0;
    b: u64 = 0xffff_ffff_ffff_ffff;
    c: u64 = 0;
    d: u64 = 0xffff_ffff_ffff_ffff;

    #asm { cpuid a, b, c, d; }

    return b, d;
}

saved_state :: () -> u64 {
    a, b, c, d: u32;
    a = 1;
    #asm { cpuid a, b, c, d; }

    // The operating system has not turned `xgetbv` on.
    if !(c & (1 << 27)) return 1;

    index: u32 = 0;
    high, low: u32;

    #asm { xgetbv high, low, index; }

    return (cast(u64) high << 32) | low;
}

main :: () {
    highest, name := maker();
    b, d := widened();

    assert(highest >= 1);
    assert(b == name[0] && d == name[1]);
    // The x87 bit is always set.
    assert((saved_state() & 1) == 1);
    print("ok\n");
}
