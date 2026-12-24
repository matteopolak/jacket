// test: only(.X64, reason = "x86-64 `#asm`")
// Ours: jaic runs the x86-64 instruction an #asm statement names
// Each x86-64 instruction that native code runs as itself, alone in an exported procedure named
// after it, and `#expand` macros whose caller does other work.
#program_export "popcnt_hw"
popcnt_hw :: (x: u64) -> u64 #c_call {
    r: u64;
    #asm POPCNT { popcnt.q r, x; }
    return r;
}

#program_export "lzcnt_hw"
lzcnt_hw :: (x: u64) -> u64 #c_call {
    r: u64;
    #asm LZCNT { lzcnt.q r, x; }
    return r;
}

#program_export "tzcnt_hw"
tzcnt_hw :: (x: u64) -> u64 #c_call {
    r: u64;
    #asm BMI1 { tzcnt.q r, x; }
    return r;
}

#program_export "blsr_hw"
blsr_hw :: (x: u64) -> u64 #c_call {
    r: u64;
    #asm BMI1 { blsr.q r, x; }
    return r;
}

#program_export "blsi_hw"
blsi_hw :: (x: u64) -> u64 #c_call {
    r: u64;
    #asm BMI1 { blsi.q r, x; }
    return r;
}

#program_export "blsmsk_hw"
blsmsk_hw :: (x: u64) -> u64 #c_call {
    r: u64;
    #asm BMI1 { blsmsk.q r, x; }
    return r;
}

#program_export "andn_hw"
andn_hw :: (x: u64, y: u64) -> u64 #c_call {
    r: u64;
    #asm BMI1 { andn.q r, x, y; }
    return r;
}

#program_export "bextr_hw"
bextr_hw :: (x: u64, y: u64) -> u64 #c_call {
    r: u64;
    #asm BMI1 { bextr.q r, x, y; }
    return r;
}

#program_export "bzhi_hw"
bzhi_hw :: (x: u64, y: u64) -> u64 #c_call {
    r: u64;
    #asm BMI2 { bzhi.q r, x, y; }
    return r;
}

#program_export "pdep_hw"
pdep_hw :: (x: u64, y: u64) -> u64 #c_call {
    r: u64;
    #asm BMI2 { pdep.q r, x, y; }
    return r;
}

#program_export "pext_hw"
pext_hw :: (x: u64, y: u64) -> u64 #c_call {
    r: u64;
    #asm BMI2 { pext.q r, x, y; }
    return r;
}

#program_export "shlx_hw"
shlx_hw :: (x: u64, y: u64) -> u64 #c_call {
    r: u64;
    #asm BMI2 { shlx.q r, x, y; }
    return r;
}

#program_export "shrx_hw"
shrx_hw :: (x: u64, y: u64) -> u64 #c_call {
    r: u64;
    #asm BMI2 { shrx.q r, x, y; }
    return r;
}

#program_export "sarx_hw"
sarx_hw :: (x: u64, y: u64) -> u64 #c_call {
    r: u64;
    #asm BMI2 { sarx.q r, x, y; }
    return r;
}

#program_export "rorx_hw"
rorx_hw :: (x: u64) -> u64 #c_call {
    r: u64;
    #asm BMI2 { rorx.q r, x, 13; }
    return r;
}

#program_export "mulx_hw"
mulx_hw :: (x: u64, y: u64) -> u64 #c_call {
    hi: u64;
    lo: u64;
    d := y;

    #asm BMI2 { mulx.q hi, lo, x, d; }

    return hi ^ lo;
}

#program_export "crc32_hw"
crc32_hw :: (x: u64, y: u64) -> u64 #c_call {
    r := x;
    #asm SSE4_2 { crc32.q r, y; }
    return r;
}

#program_export "adcx_hw"
adcx_hw :: (x: u64, y: u64) -> u64 #c_call {
    r := x;
    #asm ADX { cmp.q y, x; adcx.q r, y; }
    return r;
}

#program_export "adox_hw"
adox_hw :: (x: u64, y: u64) -> u64 #c_call {
    r := x;
    #asm ADX { add.q r, y; adox.q r, y; }
    return r;
}

#program_export "movbe_hw"
movbe_hw :: (at: *u64) -> u64 #c_call {
    r: u64;
    #asm MOVBE { movbe.q r, [at]; }
    return r;
}

#program_export "movbe_store_hw"
movbe_store_hw :: (at: *u64, v: u64) #c_call {
    #asm MOVBE { movbe.q [at], v; }
}

#program_export "aesenc_hw"
aesenc_hw :: (a: *u64, b: *u64) #c_call {
    #asm {
        movdqu.x s:, [a];
        movdqu.x k:, [b];
        aesenc.x s, s, k;
        movdqu.x [a], s;
    }
}

#program_export "aesenclast_hw"
aesenclast_hw :: (a: *u64, b: *u64) #c_call {
    #asm {
        movdqu.x s:, [a];
        movdqu.x k:, [b];
        aesenclast.x s, s, k;
        movdqu.x [a], s;
    }
}

#program_export "aesdec_hw"
aesdec_hw :: (a: *u64, b: *u64) #c_call {
    #asm {
        movdqu.x s:, [a];
        movdqu.x k:, [b];
        aesdec.x s, s, k;
        movdqu.x [a], s;
    }
}

#program_export "aesdeclast_hw"
aesdeclast_hw :: (a: *u64, b: *u64) #c_call {
    #asm {
        movdqu.x s:, [a];
        movdqu.x k:, [b];
        aesdeclast.x s, s, k;
        movdqu.x [a], s;
    }
}

#program_export "aesimc_hw"
aesimc_hw :: (a: *u64, b: *u64) #c_call {
    #asm {
        movdqu.x s:, [a];
        movdqu.x k:, [b];
        aesimc.x s, k;
        movdqu.x [a], s;
    }
}

#program_export "aeskeygenassist_hw"
aeskeygenassist_hw :: (a: *u64, b: *u64) #c_call {
    #asm {
        movdqu.x s:, [a];
        movdqu.x k:, [b];
        aeskeygenassist.x s, k, 27;
        movdqu.x [a], s;
    }
}

#program_export "pclmulqdq_hw"
pclmulqdq_hw :: (a: *u64, b: *u64) #c_call {
    #asm {
        movdqu.x s:, [a];
        movdqu.x k:, [b];
        pclmulqdq.x s, s, k, 0x10;
        movdqu.x [a], s;
    }
}

count_bits :: (value: u64) -> u64 #expand {
    result: u64;
    #asm POPCNT { popcnt.q result, value; }
    return result;
}

extract_bits :: (a: u64, b: u64) -> u64 #expand {
    result: u64 = ---;
    #asm BMI2 { pext.q result, a, b; }
    return result;
}

// The caller's own shift and mask stay ordinary instructions: the blocks in the macros name
// features, which must not let the compiler use them anywhere else.
#program_export "macro_caller"
macro_caller :: (x: u64, mask: u64, s: u64) -> u64 #c_call {
    return extract_bits(x, mask) + count_bits(x) + (x >> (s & 63)) + (x & ~mask);
}

main :: () {}

// What `Extensions/SIMD` counts bits with: compiled for the build's processor, unlike `#asm`.
population_count :: (x: u64) -> u64 #intrinsic;
trailing_zero_count :: (x: u64) -> u64 #intrinsic;
leading_zero_count :: (x: u64) -> u64 #intrinsic;

#program_export "portable_counts"
portable_counts :: (x: u64) -> u64 #c_call {
    return population_count(x) | (trailing_zero_count(x) << 8) | (leading_zero_count(x) << 16);
}
