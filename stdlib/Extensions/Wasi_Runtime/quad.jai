// IEEE binary128 arithmetic: the soft-float helpers LLVM calls for `fp128` in C code linked into
// a wasm program, which has no 128-bit float instructions (jaic's own `float128` code calls
// internal/soft-numbers directly). WASI builds link no compiler-rt, so they are here, under
// compiler-rt's names and wasm calling convention: a binary128 argument is two i64s (low half
// first) and a binary128 result is written through a pointer passed first.

#scope_module

// The compiler-rt entry points.

#program_export "__addtf3"
wasi_addtf3 :: (result: *Quad, a_low: u64, a_high: u64, b_low: u64, b_high: u64) #c_call {
    result.* = quad_add(a_low, a_high, b_low, b_high);
}

#program_export "__subtf3"
wasi_subtf3 :: (result: *Quad, a_low: u64, a_high: u64, b_low: u64, b_high: u64) #c_call {
    result.* = quad_add(a_low, a_high, b_low, b_high ^ SIGN_BIT);
}

#program_export "__multf3"
wasi_multf3 :: (result: *Quad, a_low: u64, a_high: u64, b_low: u64, b_high: u64) #c_call {
    result.* = quad_multiply(a_low, a_high, b_low, b_high);
}

#program_export "__divtf3"
wasi_divtf3 :: (result: *Quad, a_low: u64, a_high: u64, b_low: u64, b_high: u64) #c_call {
    result.* = quad_divide(a_low, a_high, b_low, b_high);
}

#program_export "__negtf2"
wasi_negtf2 :: (result: *Quad, a_low: u64, a_high: u64) #c_call {
    result.* = .{ a_low, a_high ^ SIGN_BIT };
}

// Comparisons: zero for equal (and for `>=`/`<=` when it holds), negative or positive for the
// order, and NaN reported so that the comparison it stands for comes out false.
#program_export "__eqtf2"
wasi_eqtf2 :: (a_low: u64, a_high: u64, b_low: u64, b_high: u64) -> s32 #c_call {
    order := quad_compare(a_low, a_high, b_low, b_high);
    return ifx order == 2 then 1 else order;
}

#program_export "__netf2"
wasi_netf2 :: (a_low: u64, a_high: u64, b_low: u64, b_high: u64) -> s32 #c_call {
    return wasi_eqtf2(a_low, a_high, b_low, b_high);
}

#program_export "__lttf2"
wasi_lttf2 :: (a_low: u64, a_high: u64, b_low: u64, b_high: u64) -> s32 #c_call {
    return wasi_eqtf2(a_low, a_high, b_low, b_high);
}

#program_export "__letf2"
wasi_letf2 :: (a_low: u64, a_high: u64, b_low: u64, b_high: u64) -> s32 #c_call {
    return wasi_eqtf2(a_low, a_high, b_low, b_high);
}

#program_export "__cmptf2"
wasi_cmptf2 :: (a_low: u64, a_high: u64, b_low: u64, b_high: u64) -> s32 #c_call {
    return wasi_eqtf2(a_low, a_high, b_low, b_high);
}

#program_export "__gttf2"
wasi_gttf2 :: (a_low: u64, a_high: u64, b_low: u64, b_high: u64) -> s32 #c_call {
    order := quad_compare(a_low, a_high, b_low, b_high);
    return ifx order == 2 then -1 else order;
}

#program_export "__getf2"
wasi_getf2 :: (a_low: u64, a_high: u64, b_low: u64, b_high: u64) -> s32 #c_call {
    return wasi_gttf2(a_low, a_high, b_low, b_high);
}

#program_export "__unordtf2"
wasi_unordtf2 :: (a_low: u64, a_high: u64, b_low: u64, b_high: u64) -> s32 #c_call {
    return cast(s32) ifx quad_compare(a_low, a_high, b_low, b_high) == 2 then 1 else 0;
}

#program_export "__extenddftf2"
wasi_extenddftf2 :: (result: *Quad, x: float64) #c_call {
    result.* = extend(x);
}

#program_export "__extendsftf2"
wasi_extendsftf2 :: (result: *Quad, x: float32) #c_call {
    wasi_extenddftf2(result, x);
}

#program_export "__trunctfdf2"
wasi_trunctfdf2 :: (low: u64, high: u64) -> float64 #c_call {
    return narrow(low, high, FLOAT64_FORMAT);
}

// The float64 from `narrow` is exactly a float32 here.
#program_export "__trunctfsf2"
wasi_trunctfsf2 :: (low: u64, high: u64) -> float32 #c_call {
    return cast(float32) narrow(low, high, FLOAT32_FORMAT);
}

#program_export "__fixtfdi"
wasi_fixtfdi :: (low: u64, high: u64) -> s64 #c_call {
    negative, magnitude := quad_to_integer(low, high, S64_MIN, cast(u64) S64_MAX);
    if negative return cast,no_check(s64) (0 - magnitude);
    return cast,no_check(s64) magnitude;
}

#program_export "__fixunstfdi"
wasi_fixunstfdi :: (low: u64, high: u64) -> u64 #c_call {
    negative, magnitude := quad_to_integer(low, high, 0, 0xffff_ffff_ffff_ffff);
    if negative return 0;
    return magnitude;
}

#program_export "__fixtfsi"
wasi_fixtfsi :: (low: u64, high: u64) -> s32 #c_call {
    negative, magnitude := quad_to_integer(low, high, -0x8000_0000, 0x7fff_ffff);
    if negative return cast,no_check(s32) (0 - magnitude);
    return cast,no_check(s32) magnitude;
}

#program_export "__fixunstfsi"
wasi_fixunstfsi :: (low: u64, high: u64) -> u32 #c_call {
    negative, magnitude := quad_to_integer(low, high, 0, 0xffff_ffff);
    if negative return 0;
    return cast,no_check(u32) magnitude;
}

// From integers: exact, as 64 bits fit in 113.
#program_export "__floatditf"
wasi_floatditf :: (result: *Quad, x: s64) #c_call {
    magnitude := ifx x < 0 then 0 - cast,no_check(u64) x else cast(u64) x;
    result.* = quad_from_exact(x < 0, 0, magnitude, 0);
}

#program_export "__floatunditf"
wasi_floatunditf :: (result: *Quad, x: u64) #c_call {
    result.* = quad_from_exact(false, 0, x, 0);
}

#program_export "__floatsitf"
wasi_floatsitf :: (result: *Quad, x: s32) #c_call {
    wasi_floatditf(result, x);
}

#program_export "__floatunsitf"
wasi_floatunsitf :: (result: *Quad, x: u32) #c_call {
    wasi_floatunditf(result, x);
}
