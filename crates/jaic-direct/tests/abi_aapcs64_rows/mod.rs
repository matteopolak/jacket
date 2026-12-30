//! Ours: the hand-worked table of signatures for `abi_aapcs64`, kept apart so each file stays short.

use super::*;

#[allow(clippy::too_many_lines, clippy::vec_init_then_push)]
pub(crate) fn rows() -> Vec<Row> {
    use T::{Apple as Ap, Linux as L, Win as W};
    use Ty::{F32 as TF32, F64 as TF64, I8 as T8, I32 as T32, I64 as T64};

    let v = R::Void;
    let h = |args: &str, extra: &str| format!("{args} {extra}").trim().to_string();
    let mut t = Vec::new();

    // 6.8.2 stage C, C.1 and C.9: a float takes the next of v0-v7, an integer or pointer the next
    // of x0-x7; the two counters are independent (NSRN and NGRN).
    t.push(row("one i32", L, vec![I32], v.clone(), "x0", "", 0));
    t.push(row("pointer", L, vec![PTR], v.clone(), "x0", "", 0));
    t.push(row("one f32", L, vec![F32], v.clone(), "v0", "", 0));
    t.push(row(
        "counters are separate",
        L,
        vec![I32, F64, I64, F32],
        v.clone(),
        "x0 v0 x1 v1",
        "",
        0,
    ));
    t.push(row("eight ints", L, rep(&I64, 8), v.clone(), X8, "", 0));
    t.push(row("eight floats", L, rep(&F64, 8), v.clone(), V8, "", 0));
    // C.15 to C.17: what does not fit goes to the stack in 8-byte slots, in order.
    t.push(row(
        "nine ints",
        L,
        rep(&I64, 9),
        v.clone(),
        h(X8, "s0"),
        "",
        16,
    ));
    t.push(row(
        "ten i32",
        L,
        rep(&I32, 10),
        v.clone(),
        h(X8, "s0 s8"),
        "",
        16,
    ));
    t.push(row(
        "nine floats",
        L,
        rep(&F64, 9),
        v.clone(),
        h(V8, "s0"),
        "",
        16,
    ));
    t.push(row(
        "stack ints, free floats",
        L,
        cat(&[rep(&I64, 9), vec![F64]]),
        v.clone(),
        h(X8, "s0 v0"),
        "",
        16,
    ));
    t.push(row(
        "stack floats, free ints",
        L,
        cat(&[rep(&F64, 9), vec![I32]]),
        v.clone(),
        h(V8, "s0 x0"),
        "",
        16,
    ));
    t.push(row(
        "small scalars take whole slots",
        L,
        cat(&[rep(&I64, 8), vec![I8, I16, I32, I64]]),
        v.clone(),
        h(X8, "s0 s8 s16 s24"),
        "",
        32,
    ));
    t.push(row(
        "floats on the stack",
        L,
        cat(&[rep(&F64, 8), vec![F32, F32]]),
        v.clone(),
        h(V8, "s0 s8"),
        "",
        16,
    ));
    t.push(row(
        "windows slots",
        W,
        cat(&[rep(&I64, 8), vec![I8, I16, I32]]),
        v.clone(),
        h(X8, "s0 s8 s16"),
        "",
        32,
    ));
    // Apple: a scalar on the stack takes its natural size and alignment.
    t.push(row(
        "apple packs small scalars",
        Ap,
        cat(&[rep(&I64, 8), vec![I8, I16, I32, I64]]),
        v.clone(),
        h(X8, "s0 s2 s4 s8"),
        "",
        16,
    ));
    t.push(row(
        "apple packs bytes",
        Ap,
        cat(&[rep(&I64, 8), vec![I8, I8, I8, I32, I8]]),
        v.clone(),
        h(X8, "s0 s1 s2 s4 s8"),
        "",
        16,
    ));
    t.push(row(
        "apple packs floats",
        Ap,
        cat(&[rep(&F64, 8), vec![F32, F32, I8]]),
        v.clone(),
        h(V8, "s0 s4 x0"),
        "",
        16,
    ));
    t.push(row(
        "apple pads before a wide scalar",
        Ap,
        cat(&[rep(&I64, 8), vec![I8, I64, I8, I32]]),
        v.clone(),
        h(X8, "s0 s8 s16 s20"),
        "",
        32,
    ));
    // The internal convention keeps 8-byte slots everywhere.
    t.push(jai(row(
        "jai on apple packs",
        Ap,
        cat(&[rep(&I64, 8), vec![I8, I8]]),
        v.clone(),
        h(X8, "s0 s1"),
        "",
        16,
    )));
    t.push(jai(row(
        "jai scalars",
        L,
        vec![I64, F64, I32],
        v.clone(),
        "x0 v0 x1",
        "",
        0,
    )));

    // Results, 6.9: scalars in x0:x1 and v0:v1; the internal convention puts the rest in 8-byte
    // slots after the arguments.
    let sc = |t: &[Ty]| R::Scalars(t.to_vec());

    t.push(jai(row("returns i64", L, vec![], sc(&[T64]), "", "x0", 0)));
    t.push(jai(row("returns f64", L, vec![], sc(&[TF64]), "", "v0", 0)));
    t.push(jai(row(
        "returns two ints",
        L,
        vec![],
        sc(&[T64, T32]),
        "",
        "x0,x1",
        0,
    )));
    t.push(jai(row(
        "returns two floats",
        L,
        vec![],
        sc(&[TF64, TF32]),
        "",
        "v0,v1",
        0,
    )));
    t.push(jai(row(
        "returns int and float",
        L,
        vec![],
        sc(&[T64, TF64]),
        "",
        "x0,v0",
        0,
    )));
    t.push(jai(row(
        "returns two ints and a float",
        L,
        vec![],
        sc(&[T64, T8, TF64]),
        "",
        "x0,x1,v0",
        0,
    )));
    t.push(jai(row(
        "third int result spills",
        L,
        vec![],
        sc(&[T64, T64, T64]),
        "",
        "x0,x1+s0",
        16,
    )));
    t.push(jai(row(
        "five int results",
        L,
        vec![],
        sc(&[T64; 5]),
        "",
        "x0,x1+s0",
        32,
    )));
    t.push(jai(row(
        "a spill stops the rest",
        L,
        vec![],
        sc(&[T64, T64, T64, TF64]),
        "",
        "x0,x1+s0",
        16,
    )));
    t.push(jai(row(
        "third float result spills",
        L,
        vec![],
        sc(&[TF64, TF64, TF64]),
        "",
        "v0,v1+s0",
        16,
    )));
    t.push(jai(row(
        "spill follows the stack arguments",
        L,
        rep(&I64, 9),
        sc(&[T64, T64, T64]),
        h(X8, "s0"),
        "x0,x1+s8",
        16,
    )));
    t.push(jai(row(
        "spill after three stack arguments",
        L,
        rep(&I64, 11),
        sc(&[T64, T64, T64, T64]),
        h(X8, "s0 s8 s16"),
        "x0,x1+s24",
        48,
    )));

    // Stage B and stage C for aggregates. A homogeneous float aggregate takes one v register per
    // member (C.2); another aggregate of at most 16 bytes takes one x register per 8 bytes (C.12).
    t.push(row(
        "hfa of two floats",
        L,
        vec![A(st(&[Ty::F32, Ty::F32]))],
        v.clone(),
        "f32@0=v0,f32@4=v1",
        "",
        0,
    ));
    t.push(row(
        "hfa of three floats",
        L,
        vec![A(st(&[Ty::F32; 3]))],
        v.clone(),
        "f32@0=v0,f32@4=v1,f32@8=v2",
        "",
        0,
    ));
    t.push(row(
        "hfa of four doubles",
        L,
        vec![A(st(&[Ty::F64; 4]))],
        v.clone(),
        "f64@0=v0,f64@8=v1,f64@16=v2,f64@24=v3",
        "",
        0,
    ));
    t.push(row(
        "two hfas",
        L,
        vec![A(st(&[Ty::F64; 4])), A(st(&[Ty::F64; 4]))],
        v.clone(),
        "f64@0=v0,f64@8=v1,f64@16=v2,f64@24=v3 f64@0=v4,f64@8=v5,f64@16=v6,f64@24=v7",
        "",
        0,
    ));
    t.push(row(
        "hfa of an array",
        L,
        vec![A(arr(Ty::F32, 2))],
        v.clone(),
        "f32@0=v0,f32@4=v1",
        "",
        0,
    ));
    // C.3: an HFA that does not fit sets NSRN to 8; it is copied to the stack (C.4 to C.6) and no
    // later float uses a register.
    t.push(row(
        "hfa past the registers",
        L,
        cat(&[rep(&F64, 6), vec![A(st(&[Ty::F64; 4])), F64, I64]]),
        v.clone(),
        "v0 v1 v2 v3 v4 v5 copy(0,32,8) s32 x0",
        "",
        48,
    ));
    t.push(row(
        "hfa fits exactly",
        L,
        cat(&[rep(&F64, 4), vec![A(st(&[Ty::F64; 4])), F64]]),
        v.clone(),
        "v0 v1 v2 v3 f64@0=v4,f64@8=v5,f64@16=v6,f64@24=v7 s0",
        "",
        16,
    ));
    // A binary128 `long double` (Linux): one q register per member (C.2), and on the stack a
    // 16-byte aligned copy (C.3 to C.6); as a result, v0 to v3 (section 6.9).
    t.push(row(
        "a quad long double",
        L,
        vec![A(st(&[Ty::F128])), F64],
        v.clone(),
        "f128@0=v0 v1",
        "",
        0,
    ));
    t.push(row(
        "a pair of quads",
        L,
        vec![A(st(&[Ty::F128])), A(st(&[Ty::F128, Ty::F128]))],
        v.clone(),
        "f128@0=v0 f128@0=v1,f128@16=v2",
        "",
        0,
    ));
    t.push(row(
        "quads past the registers",
        L,
        cat(&[rep(&F64, 7), vec![A(st(&[Ty::F128, Ty::F128])), F64]]),
        v.clone(),
        "v0 v1 v2 v3 v4 v5 v6 copy(0,32,16) s32",
        "",
        48,
    ));
    t.push(row(
        "returns a quad",
        L,
        vec![],
        R::Agg(st(&[Ty::F128])),
        "-",
        "f128@0=v0",
        0,
    ));
    // clang: an aggregate of floats after eight floats (aarch64-linux-gnu, aarch64-pc-windows-msvc,
    // arm64-apple-macos).
    let h3 = || A(st(&[Ty::F32; 3]));

    t.push(row(
        "stack hfa then float, linux",
        L,
        cat(&[rep(&F64, 8), vec![h3(), I64, F32]]),
        v.clone(),
        h(V8, "copy(0,12,8) x0 s16"),
        "",
        32,
    ));
    t.push(row(
        "stack hfa then float, windows",
        W,
        cat(&[rep(&F64, 8), vec![h3(), I64, F32]]),
        v.clone(),
        h(V8, "copy(0,12,8) x0 s16"),
        "",
        32,
    ));
    t.push(row(
        "stack hfa then float, apple",
        Ap,
        cat(&[rep(&F64, 8), vec![h3(), I64, F32]]),
        v.clone(),
        h(V8, "copy(0,12,4) x0 s12"),
        "",
        16,
    ));
    // Integer aggregates.
    let i16b = || A(st(&[Ty::I64, Ty::I64]));

    t.push(row(
        "two eightbytes",
        L,
        vec![i16b()],
        v.clone(),
        "i64@0=x0,i64@8=x1",
        "",
        0,
    ));
    t.push(row(
        "i32 and i64",
        L,
        vec![A(st(&[Ty::I32, Ty::I64]))],
        v.clone(),
        "i64@0=x0,i64@8=x1",
        "",
        0,
    ));
    t.push(row(
        "mixed int and double is not an hfa",
        L,
        vec![A(st(&[Ty::I64, Ty::F64]))],
        v.clone(),
        "i64@0=x0,i64@8=x1",
        "",
        0,
    ));
    t.push(row(
        "small mixed fields",
        L,
        vec![A(st(&[Ty::I16, Ty::I8, Ty::I32]))],
        v.clone(),
        "i64@0=x0",
        "",
        0,
    ));
    t.push(row(
        "three bytes",
        L,
        vec![A(st(&[Ty::I8; 3]))],
        v.clone(),
        "i64@0=x0",
        "",
        0,
    ));
    t.push(row(
        "twelve bytes",
        L,
        vec![A(arr(Ty::I32, 3))],
        v.clone(),
        "i64@0=x0,i32@8=x1",
        "",
        0,
    ));
    t.push(row(
        "nine bytes",
        L,
        vec![A(arr(Ty::I8, 9))],
        v.clone(),
        "i64@0=x0,i8@8=x1",
        "",
        0,
    ));
    t.push(row(
        "empty aggregate",
        L,
        vec![A(raw(0, 1, &[]))],
        v.clone(),
        "",
        "",
        0,
    ));
    // C.13: an aggregate that does not fit the registers left sets NGRN to 8.
    t.push(row(
        "two eightbytes with one register left",
        L,
        cat(&[rep(&I64, 7), vec![i16b(), I64]]),
        v.clone(),
        "x0 x1 x2 x3 x4 x5 x6 copy(0,16,8) s16",
        "",
        32,
    ));
    t.push(row(
        "one eightbyte takes the last register",
        L,
        cat(&[rep(&I64, 7), vec![A(st(&[Ty::I64])), I64]]),
        v.clone(),
        "x0 x1 x2 x3 x4 x5 x6 i64@0=x7 s0",
        "",
        16,
    ));
    t.push(row(
        "two eightbytes with two left",
        L,
        cat(&[rep(&I64, 6), vec![i16b(), I64]]),
        v.clone(),
        "x0 x1 x2 x3 x4 x5 i64@0=x6,i64@8=x7 s0",
        "",
        16,
    ));
    t.push(row(
        "twelve bytes on the stack",
        L,
        cat(&[rep(&I64, 7), vec![A(arr(Ty::I32, 3)), I64]]),
        v.clone(),
        "x0 x1 x2 x3 x4 x5 x6 copy(0,12,8) s16",
        "",
        32,
    ));
    t.push(row(
        "stack copy then float register",
        L,
        cat(&[rep(&I64, 7), vec![i16b(), F64]]),
        v.clone(),
        "x0 x1 x2 x3 x4 x5 x6 copy(0,16,8) v0",
        "",
        16,
    ));
    // C.10: an aggregate of 16-byte alignment starts at an even register, except on Apple.
    // clang, as `e1(int, __int128 struct, int)`.
    let a16 = || A(raw(16, 16, &[(0, Ty::I64), (8, Ty::I64)]));

    t.push(row(
        "aligned 16 skips a register, linux",
        L,
        vec![I32, a16(), I32],
        v.clone(),
        "x0 i64@0=x2,i64@8=x3 x4",
        "",
        0,
    ));
    t.push(row(
        "aligned 16 skips a register, windows",
        W,
        vec![I32, a16(), I32],
        v.clone(),
        "x0 i64@0=x2,i64@8=x3 x4",
        "",
        0,
    ));
    t.push(row(
        "aligned 16 does not skip, apple",
        Ap,
        vec![I32, a16(), I32],
        v.clone(),
        "x0 i64@0=x1,i64@8=x2 x3",
        "",
        0,
    ));
    t.push(row(
        "aligned 16 at an even register",
        L,
        vec![I32, I32, a16()],
        v.clone(),
        "x0 x1 i64@0=x2,i64@8=x3",
        "",
        0,
    ));
    t.push(row(
        "aligned 16 on the stack",
        L,
        cat(&[rep(&I64, 7), vec![a16(), I64]]),
        v.clone(),
        "x0 x1 x2 x3 x4 x5 x6 copy(0,16,16) s16",
        "",
        32,
    ));
    t.push(row(
        "aligned 16 on the stack, apple",
        Ap,
        cat(&[rep(&I64, 8), vec![I8, a16(), I8]]),
        v.clone(),
        h(X8, "s0 copy(16,16,16) s32"),
        "",
        48,
    ));
    // B.3: an aggregate larger than 16 bytes (not an HFA) is copied and its address passed.
    t.push(row(
        "three eightbytes by reference",
        L,
        vec![A(st(&[Ty::I64; 3]))],
        v.clone(),
        "ind(x0,24,8)",
        "",
        0,
    ));
    t.push(row(
        "reference after eight ints",
        L,
        cat(&[rep(&I64, 8), vec![A(st(&[Ty::I64; 3])), I64]]),
        v.clone(),
        h(X8, "ind(s0,24,8) s8"),
        "",
        16,
    ));
    t.push(row(
        "reference with a pointer taken",
        Ap,
        cat(&[rep(&I64, 7), vec![A(st(&[Ty::I64; 3])), I64]]),
        v.clone(),
        "x0 x1 x2 x3 x4 x5 x6 ind(x7,24,8) s0",
        "",
        16,
    ));
    t.push(row(
        "five floats are not an hfa",
        L,
        vec![A(st(&[Ty::F32; 5]))],
        v.clone(),
        "ind(x0,20,4)",
        "",
        0,
    ));
    t.push(row(
        "a kilobyte by reference",
        L,
        vec![A(arr(Ty::I64, 128))],
        v.clone(),
        "ind(x0,1024,8)",
        "",
        0,
    ));
    t.push(row(
        "hfa of floats then reference",
        L,
        vec![A(st(&[Ty::F32; 2])), A(st(&[Ty::F64; 5]))],
        v.clone(),
        "f32@0=v0,f32@4=v1 ind(x0,40,8)",
        "",
        0,
    ));

    // Stack copies of aggregates, C.14 to C.17 (and Apple's rounding to alignment).
    // clang, as `s2(8 longs, {char}, {char[3]}, {int[3]}, char, long)` for each target.
    let c1 = || A(raw(1, 1, &[(0, Ty::I8)]));
    let c3 = || A(st(&[Ty::I8; 3]));
    let i12 = || A(arr(Ty::I32, 3));
    let mid = cat(&[rep(&I64, 8), vec![c1(), c3(), i12(), I8, I64]]);

    t.push(row(
        "small copies, linux",
        L,
        mid.clone(),
        v.clone(),
        h(X8, "copy(0,1,8) copy(8,3,8) copy(16,12,8) s32 s40"),
        "",
        48,
    ));
    t.push(row(
        "small copies, windows",
        W,
        mid.clone(),
        v.clone(),
        h(X8, "copy(0,1,8) copy(8,3,8) copy(16,12,8) s32 s40"),
        "",
        48,
    ));
    t.push(row(
        "small copies, apple",
        Ap,
        mid,
        v.clone(),
        h(X8, "copy(0,1,8) copy(8,3,8) copy(16,12,8) s32 s40"),
        "",
        48,
    ));
    // clang, as `s1(8 longs, char, short, int, long, float, struct { float x3 }, char, long)`.
    let s1 = cat(&[rep(&I64, 8), vec![I8, I16, I32, I64, F32, h3(), I8, I64]]);

    t.push(row(
        "mixed stack, linux",
        L,
        s1.clone(),
        v.clone(),
        h(X8, "s0 s8 s16 s24 v0 f32@0=v1,f32@4=v2,f32@8=v3 s32 s40"),
        "",
        48,
    ));
    t.push(row(
        "mixed stack, apple",
        Ap,
        s1,
        v.clone(),
        h(X8, "s0 s2 s4 s8 v0 f32@0=v1,f32@4=v2,f32@8=v3 s16 s24"),
        "",
        32,
    ));

    // 6.9: an HFA comes back in v0..v3, an integer aggregate of at most 16 bytes in x0:x1, a
    // larger one through the pointer in x8 (not returned).
    t.push(row(
        "returns an hfa",
        L,
        vec![],
        R::Agg(st(&[Ty::F32; 2])),
        "-",
        "f32@0=v0,f32@4=v1",
        0,
    ));
    t.push(row(
        "returns four doubles",
        L,
        vec![I64],
        R::Agg(st(&[Ty::F64; 4])),
        "x0 -",
        "f64@0=v0,f64@8=v1,f64@16=v2,f64@24=v3",
        0,
    ));
    t.push(row(
        "returns two eightbytes",
        L,
        vec![],
        R::Agg(st(&[Ty::I32, Ty::I64])),
        "-",
        "i64@0=x0,i64@8=x1",
        0,
    ));
    t.push(row(
        "returns twelve bytes",
        L,
        vec![],
        R::Agg(arr(Ty::I32, 3)),
        "-",
        "i64@0=x0,i32@8=x1",
        0,
    ));
    t.push(row(
        "returns eight bytes",
        L,
        vec![],
        R::Agg(st(&[Ty::I32, Ty::I32])),
        "-",
        "i64@0=x0",
        0,
    ));
    t.push(row(
        "returns three eightbytes",
        L,
        vec![I32],
        R::Agg(st(&[Ty::I64; 3])),
        "x0 -",
        "sret x8->none",
        0,
    ));
    t.push(row(
        "returns five floats",
        Ap,
        vec![],
        R::Agg(st(&[Ty::F32; 5])),
        "-",
        "sret x8->none",
        0,
    ));
    t.push(row(
        "hidden pointer takes no register",
        L,
        rep(&I64, 8),
        R::Agg(st(&[Ty::I64; 4])),
        h(X8, "-"),
        "sret x8->none",
        0,
    ));
    // The non-POD C++ result: x8 everywhere but Windows, which passes it in x0 (or x1 after
    // `this`) and returns it in x0. clang for aarch64-pc-windows-msvc.
    t.push(row(
        "forced result, linux",
        L,
        vec![I32],
        R::Forced(st(&[Ty::I64])),
        "x0 -",
        "sret x8->none",
        0,
    ));
    t.push(row(
        "forced result, apple",
        Ap,
        vec![I32],
        R::Forced(st(&[Ty::I64])),
        "x0 -",
        "sret x8->none",
        0,
    ));
    t.push(row(
        "forced result, windows",
        W,
        vec![I32],
        R::Forced(st(&[Ty::I64])),
        "x1 -",
        "sret x0->x0",
        0,
    ));
    t.push(after_this(row(
        "forced result after this",
        W,
        vec![PTR, I32],
        R::Forced(st(&[Ty::I64])),
        "x0 x2 -",
        "sret x1->x0",
        0,
    )));
    t.push(row(
        "windows results of other kinds use x8",
        W,
        vec![I32],
        R::Agg(st(&[Ty::I64; 3])),
        "x0 -",
        "sret x8->none",
        0,
    ));
    t.push(row(
        "windows returns an hfa",
        W,
        vec![],
        R::Agg(st(&[Ty::F64; 2])),
        "-",
        "f64@0=v0,f64@8=v1",
        0,
    ));

    // Variadic. AAPCS64 6.8.2 passes a variadic call like any other; Apple puts every variadic
    // argument on the stack in 8 bytes; Windows puts every argument, the fixed ones too, in x0-x7
    // and then on the stack.
    t.push(variadic(
        row(
            "linux variadic is plain",
            L,
            vec![PTR, F64, I32, i16b()],
            v.clone(),
            "x0 v0 x1 i64@0=x2,i64@8=x3",
            "",
            0,
        ),
        1,
    ));
    t.push(variadic(
        row(
            "apple variadic scalars",
            Ap,
            vec![PTR, I32, F64, I8],
            v.clone(),
            "x0 s0 s8 s16",
            "",
            32,
        ),
        1,
    ));
    // clang for arm64-apple-macos on `printf`-style calls: the fixed ones still use registers.
    t.push(variadic(
        row(
            "apple variadic after fixed floats",
            Ap,
            vec![F64, I64, I64, F32],
            v.clone(),
            "v0 x0 s0 s8",
            "",
            16,
        ),
        2,
    ));
    t.push(variadic(
        row(
            "apple variadic aggregates",
            Ap,
            vec![PTR, i16b(), A(st(&[Ty::F64; 2])), A(st(&[Ty::I64; 3]))],
            v.clone(),
            "x0 copy(0,16,8) copy(16,16,8) ind(s32,24,8)",
            "",
            48,
        ),
        1,
    ));
    t.push(variadic(
        row(
            "apple variadic aligned 16",
            Ap,
            vec![PTR, I8, a16()],
            v.clone(),
            "x0 s0 copy(16,16,16)",
            "",
            32,
        ),
        1,
    ));
    t.push(variadic(
        row(
            "windows variadic floats in integer registers",
            W,
            vec![F64, I32, F64, F32],
            v.clone(),
            "x0 x1 x2 x3",
            "",
            0,
        ),
        1,
    ));
    t.push(variadic(
        row(
            "windows variadic spills to the stack",
            W,
            rep(&F64, 10),
            v.clone(),
            h(X8, "s0 s8"),
            "",
            16,
        ),
        1,
    ));
    // clang: `v(int, ...)` called with (1, 2, 3.0, struct { float x3 }).
    t.push(variadic(
        row(
            "windows variadic aggregates",
            W,
            vec![I32, I32, F64, h3()],
            v.clone(),
            "x0 x1 x2 i64@0=x3,i32@8=x4",
            "",
            0,
        ),
        1,
    ));
    t.push(variadic(
        row(
            "windows variadic big hfa by reference",
            W,
            vec![I32, A(st(&[Ty::F64; 4]))],
            v.clone(),
            "x0 ind(x1,32,8)",
            "",
            0,
        ),
        1,
    ));
    // The arguments are laid out on a stack whose first 64 bytes are x0 to x7.
    t.push(variadic(
        row(
            "windows variadic aggregate across x7 and the stack",
            W,
            cat(&[rep(&I64, 7), vec![i16b(), F64]]),
            v.clone(),
            "x0 x1 x2 x3 x4 x5 x6 i64@0=x7,i64@8=s0 s8",
            "",
            16,
        ),
        1,
    ));
    t.push(variadic(
        row(
            "windows variadic copy at the end",
            W,
            cat(&[rep(&I64, 8), vec![i16b(), F64]]),
            v.clone(),
            "x0 x1 x2 x3 x4 x5 x6 x7 copy(0,16,8) s16",
            "",
            32,
        ),
        1,
    ));
    t.push(variadic(
        row(
            "windows fixed arguments of a variadic procedure",
            W,
            vec![F64, F32, I32],
            v.clone(),
            "x0 x1 x2",
            "",
            0,
        ),
        2,
    ));
    t.push(row(
        "windows non-variadic floats use v registers",
        W,
        vec![F64, F32, I32],
        v.clone(),
        "v0 v1 x0",
        "",
        0,
    ));
    // A float struct that a member aligns to 16: a 16-byte stack slot on Linux, an 8-byte one on
    // Windows, and on Apple its elements' alignment. clang, as `f(9 doubles or floats, struct)`.
    let d16 = || A(raw(16, 16, &[(0, Ty::F64), (8, Ty::F64)]));
    let f16 = || {
        A(raw(
            16,
            16,
            &[(0, Ty::F32), (4, Ty::F32), (8, Ty::F32), (12, Ty::F32)],
        ))
    };

    for (name, target, lead, last, args) in [
        (
            "aligned doubles on the stack, linux",
            L,
            F64,
            d16(),
            "s0 copy(16,16,16)",
        ),
        (
            "aligned doubles on the stack, apple",
            Ap,
            F64,
            d16(),
            "s0 copy(8,16,8)",
        ),
        (
            "aligned doubles on the stack, windows",
            W,
            F64,
            d16(),
            "s0 copy(8,16,8)",
        ),
        (
            "aligned floats on the stack, linux",
            L,
            F32,
            f16(),
            "s0 copy(16,16,16)",
        ),
        (
            "aligned floats on the stack, apple",
            Ap,
            F32,
            f16(),
            "s0 copy(4,16,4)",
        ),
        (
            "aligned floats on the stack, windows",
            W,
            F32,
            f16(),
            "s0 copy(8,16,8)",
        ),
    ] {
        t.push(row(
            name,
            target,
            cat(&[rep(&lead, 9), vec![last]]),
            v.clone(),
            h(V8, args),
            "",
            32,
        ));
    }

    // A packed float struct keeps its members' alignment on Apple's stack, a nested one too.
    // Checked against `clang --target=arm64-apple-macos13 -S` of a C caller: eight doubles, a
    // float, the struct, a float.
    let packed_floats = |ty: Ty, n: u64| {
        let size = if ty == Ty::F32 {
            4
        } else {
            8
        };
        let fields: Vec<(u64, Ty)> = (0..n).map(|k| (k * size, ty)).collect();

        A(raw(n * size, 1, &fields))
    };

    for (name, last, args, stack) in [
        (
            "two packed doubles on the stack, apple",
            packed_floats(Ty::F64, 2),
            "s0 copy(8,16,8) s24",
            32,
        ),
        (
            "three, as nested packed structs are, apple",
            packed_floats(Ty::F64, 3),
            "s0 copy(8,24,8) s32",
            48,
        ),
        (
            "four packed doubles on the stack, apple",
            packed_floats(Ty::F64, 4),
            "s0 copy(8,32,8) s40",
            48,
        ),
        (
            "three packed floats on the stack, apple",
            packed_floats(Ty::F32, 3),
            "s0 copy(4,12,4) s16",
            32,
        ),
        (
            "two packed floats on the stack, apple",
            packed_floats(Ty::F32, 2),
            "s0 copy(4,8,4) s12",
            16,
        ),
    ] {
        t.push(row(
            name,
            Ap,
            cat(&[rep(&F64, 8), vec![F32, last, F32]]),
            v.clone(),
            h(V8, args),
            "",
            stack,
        ));
    }

    // Two vector registers are left: the struct goes to the stack whole and uses them up.
    t.push(row(
        "three packed doubles past the registers, apple",
        Ap,
        cat(&[rep(&F64, 6), vec![packed_floats(Ty::F64, 3), F32]]),
        v.clone(),
        "v0 v1 v2 v3 v4 v5 copy(0,24,8) s24",
        "",
        32,
    ));
    t.push(variadic(
        row(
            "apple variadic aligned doubles after an odd slot",
            Ap,
            vec![I64, I64, d16()],
            v.clone(),
            "x0 s0 copy(8,16,8)",
            "",
            32,
        ),
        1,
    ));
    t
}
