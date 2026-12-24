// test: only(.X64, reason = "x86-64 `#asm`")
// Ours: jaic runs the x86-64 instruction an #asm statement names
// The `#asm` instructions that native x86-64 code runs as themselves give what compile-time
// execution computes, over every pair of a set of edge inputs (a zero mask among them). Each
// result and flag goes into a hash; `#run` and the program must agree on it.
#import "Basic";
#import "Machine_X64";

inputs := u64.[0, 1, 2, 3, 0x80000000, 0x7fffffff, 0xffffffff, 0x8000_0000_0000_0000, 0xffff_ffff_ffff_ffff, 0x9E3779B97F4A7C15, 0x00FF_00FF_00FF_00FF, 0x1234_5678_9abc_def0, 64, 32, 63, 31, 0x0804];

h: u64 = 1469598103934665603;

mix :: (v: u64) {
    h = (h ^ v) * 1099511628211;
}

f64_ :: (x: u64, y: u64) {
    r: u64;
    hi: u64;
    lo: u64;
    z: u8;
    cf: u8;
    of: u8;
    sf: u8;

    #asm { popcnt.q r, x; setz z; } mix(r);
    mix(z);
    #asm { lzcnt.q r, x; setz z; setc cf; } mix(r);
    mix(z);
    mix(cf);
    #asm { tzcnt.q r, x; setz z; setc cf; } mix(r);
    mix(z);
    mix(cf);
    #asm { blsr.q r, x; setc cf; setz z; } mix(r);
    mix(cf);
    mix(z);
    #asm { blsi.q r, x; setc cf; setz z; } mix(r);
    mix(cf);
    mix(z);
    #asm { blsmsk.q r, x; setc cf; } mix(r);
    mix(cf);
    #asm { andn.q r, x, y; setz z; sets sf; } mix(r);
    mix(z);
    mix(sf);
    #asm BMI1 { bextr.q r, x, y; setz z; } mix(r);
    mix(z);
    #asm BMI2 { bzhi.q r, x, y; setc cf; setz z; } mix(r);
    mix(cf);
    mix(z);
    #asm BMI2 { pdep.q r, x, y; } mix(r);
    #asm BMI2 { pext.q r, x, y; } mix(r);
    #asm BMI2 { shlx.q r, x, y; } mix(r);
    #asm BMI2 { shrx.q r, x, y; } mix(r);
    #asm BMI2 { sarx.q r, x, y; } mix(r);
    #asm BMI2 { rorx.q r, x, 13; } mix(r);
    #asm BMI2 { rorx.q r, x, 0; } mix(r);
    d := y;

    #asm BMI2 { mulx.q hi, lo, x, d; } mix(hi);
    mix(lo);
    r = y;
    #asm SSE4_2 { crc32.b r, x; } mix(r);
    r = y;
    #asm SSE4_2 { crc32.w r, x; } mix(r);
    r = y;
    #asm SSE4_2 { crc32.d r, x; } mix(r);
    r = y;
    #asm SSE4_2 { crc32.q r, x; } mix(r);
    r = x;
    #asm ADX { cmp.q y, x; adcx.q r, y; setc cf; adcx.q r, y; setc of; } mix(r);
    mix(cf);
    mix(of);
    r = x;
    #asm ADX { add.q r, y; adox.q r, y; seto cf; adox.q r, y; seto of; } mix(r);
    mix(cf);
    mix(of);
    mem := x;
    p := *mem;

    #asm MOVBE { movbe.q r, [p]; } mix(r);
    #asm MOVBE { movbe.q [p], y; } mix(mem);
}

f32_ :: (x: u32, y: u32) {
    r: u32;
    hi: u32;
    lo: u32;
    cf: u8;

    #asm { popcnt.d r, x; } mix(r);
    #asm { lzcnt.d r, x; setc cf; } mix(r);
    mix(cf);
    #asm { tzcnt.d r, x; setc cf; } mix(r);
    mix(cf);
    #asm { blsr.d r, x; } mix(r);
    #asm { andn.d r, x, y; } mix(r);
    #asm BMI1 { bextr.d r, x, y; } mix(r);
    #asm BMI2 { bzhi.d r, x, y; setc cf; } mix(r);
    mix(cf);
    #asm BMI2 { pdep.d r, x, y; } mix(r);
    #asm BMI2 { pext.d r, x, y; } mix(r);
    #asm BMI2 { shlx.d r, x, y; } mix(r);
    #asm BMI2 { sarx.d r, x, y; } mix(r);
    #asm BMI2 { rorx.d r, x, 7; } mix(r);
    d := y;

    #asm BMI2 { mulx.d hi, lo, x, d; } mix(hi);
    mix(lo);
    w := cast,trunc(u16) x;
    s: u16;

    #asm { popcnt.w s, w; } mix(s);
    #asm { lzcnt.w s, w; } mix(s);
    #asm { tzcnt.w s, w; } mix(s);
    mem := x;
    p := *mem;

    #asm MOVBE { movbe.d r, [p]; } mix(r);
    #asm MOVBE { movbe.w [p], w; } mix(mem);
}

aes :: (x: u64, y: u64) {
    a := u64.[x, y, x * 3, y * 5];
    b := u64.[y, x, ~x, ~y];
    pa := a.data;
    pb := b.data;
    out: [2] u64;
    po := out.data;

    #asm {
        movdqu.x s:, [pa]; movdqu.x k:, [pb];
        aesenc.x s, s, k; aesenclast.x s, s, k; aesdec.x s, s, k; aesdeclast.x s, s, k;
        aesimc.x s, s; aeskeygenassist.x s, s, 27;
        pclmulqdq.x s, s, k, 0x11; pclmulqdq.x s, s, k, 0x10;
        movdqu.x [po], s;
    }

    mix(out[0]);
    mix(out[1]);
}

// The 256-bit forms need VAES and VPCLMULQDQ, which AVX2 does not include: Skylake and Coffee Lake stop at
// them as illegal instructions. They have a hash of their own, compared only where the CPU has them.
wide_aes :: (x: u64, y: u64) {
    a := u64.[x, y, x * 3, y * 5];
    b := u64.[y, x, ~x, ~y];
    pa := a.data;
    pb := b.data;
    wide: [4] u64;
    pw := wide.data;

    #asm AVX2 {
        movdqu.y s:, [pa]; movdqu.y k:, [pb];
        vaesenc.y s, s, k;
        vpclmulqdq.y s, s, k, 0x01;
        movdqu.y [pw], s;
    }

    for wide mix(it);
}

run :: () -> u64 {
    for x: inputs for y : inputs {
        f64_(x, y);
        f32_(cast,trunc(u32) x, cast,trunc(u32) y);
        aes(x, y);
    }

    return h;
}

run_wide :: () -> u64 {
    h = 1469598103934665603;

    for x: inputs for y : inputs wide_aes(x, y);

    return h;
}

COMPILE_TIME :: #run run();
COMPILE_TIME_WIDE :: #run run_wide();

main :: () {
    h = 1469598103934665603;
    computed := run();

    if computed != COMPILE_TIME {
        print("FAIL: 0x% when run, 0x% at compile time\n", formatInt(computed, base = 16), formatInt(COMPILE_TIME, base = 16));
        exit(1);
    }

    leaves := get_cpu_info().feature_leaves;

    if check_feature(leaves, .VAES) && check_feature(leaves, .VPCLMULQDQ) {
        computed_wide := run_wide();

        if computed_wide != COMPILE_TIME_WIDE {
            print("FAIL: wide AES gives 0x% when run, 0x% at compile time\n", formatInt(computed_wide, base = 16), formatInt(COMPILE_TIME_WIDE, base = 16));
            exit(1);
        }
    }

    print("asm instructions match\n");
}
