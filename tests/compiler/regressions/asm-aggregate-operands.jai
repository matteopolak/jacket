// test: only(.X64, reason = "x86-64 `#asm`")
// Ours: an array or union variable in a vector instruction is a vector register wherever the
// instruction takes one, so two of them in one line need no memory-to-memory form.
#import "Basic";

Wide :: union {
    struct {
        low, high: u64;
    };
    bytes: [16] u8;
}

// The operand an instruction fixes in `xmm0` is a register too: an array parameter there is
// that register, not memory.
blend :: (a: [4] u32, b: [4] u32, mask: [4] u32) -> [4] u32 {
    out := a;

    #asm { blendvps out, b, mask; }

    return out;
}

main :: () {
    picked := blend(u32.[1, 2, 3, 4], u32.[5, 6, 7, 8], u32.[0x8000_0000, 0, 0x8000_0000, 0]);

    assert(picked[0] == 5 && picked[1] == 2 && picked[2] == 7 && picked[3] == 4);

    key, copy, text: Wide;
    key.low = 0x0f0f0f0f0f0f0f0f;
    key.high = 1;
    text.low = 0xff;
    text.high = 3;

    #asm {
        movdqa copy, key;
        pxor text, key;
    }

    assert(copy.low == key.low && copy.high == 1);
    assert(text.low == 0x0f0f0f0f0f0f0ff0 && text.high == 2);

    // Not on a 16-byte boundary: a memory operand of `pxor` would fault here.
    pad: struct {
        skip: u64;
        value: Wide;
    } #align 16;

    pad.value = key;
    odd := *pad.value;
    local := odd.*;

    #asm { pxor local, local; }

    assert(local.low == 0 && local.high == 0);

    wide, wide_copy: [4] float64;
    for 0..3 wide[it] = cast(float64) it;

    #asm AVX {
        movupd wide_copy, wide;
        mulpd wide_copy, wide, wide;
    }

    for 0..3 assert(wide_copy[it] == cast(float64) (it * it));

    print("ok\n");
}
