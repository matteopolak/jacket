//! Ours: the hand-worked table of signatures for `abi_sysv`, kept apart so each file stays short.

use super::*;

#[allow(clippy::too_many_lines, clippy::vec_init_then_push)]
pub(crate) fn rows() -> Vec<Row> {
    use Ty::{F32 as TF32, F64 as TF64, F80, F128, I8 as T8, I16 as T16, I32 as T32, I64 as T64};

    let sc = |t: &[Ty]| R::Scalars(t.to_vec());
    let v = R::Void;
    let ints6 = "rdi rsi rdx rcx r8 r9";
    let mut t = Vec::new();

    // 3.2.3 Parameter Passing, rule 1-2: INTEGER scalars take rdi, rsi, rdx, rcx, r8, r9 in
    // order, SSE scalars take xmm0-xmm7, the rest go to the stack in eightbyte slots, in order.
    t.push(row("one i32", vec![I32], v.clone(), "rdi", "", 0));
    t.push(row("pointer", vec![PTR], v.clone(), "rdi", "", 0));
    t.push(row("six ints", rep(&I64, 6), v.clone(), ints6, "", 0));
    t.push(row(
        "seven ints",
        rep(&I64, 7),
        v.clone(),
        "rdi rsi rdx rcx r8 r9 s0",
        "",
        16,
    ));
    t.push(row(
        "eight ints",
        rep(&I32, 8),
        v.clone(),
        "rdi rsi rdx rcx r8 r9 s0 s8",
        "",
        16,
    ));
    t.push(row(
        "nine ints",
        rep(&I8, 9),
        v.clone(),
        "rdi rsi rdx rcx r8 r9 s0 s8 s16",
        "",
        32,
    ));
    t.push(row(
        "eight doubles",
        rep(&F64, 8),
        v.clone(),
        "xmm0 xmm1 xmm2 xmm3 xmm4 xmm5 xmm6 xmm7",
        "",
        0,
    ));
    t.push(row(
        "nine doubles",
        rep(&F64, 9),
        v.clone(),
        "xmm0 xmm1 xmm2 xmm3 xmm4 xmm5 xmm6 xmm7 s0",
        "",
        16,
    ));
    t.push(row(
        "floats",
        rep(&F32, 3),
        v.clone(),
        "xmm0 xmm1 xmm2",
        "",
        0,
    ));
    t.push(row(
        "classes are counted apart",
        vec![I64, F64, I32, F32],
        v.clone(),
        "rdi xmm0 rsi xmm1",
        "",
        0,
    ));
    t.push(row(
        "both classes overflow",
        cat(rep(&I64, 7), rep(&F64, 9)),
        v.clone(),
        "rdi rsi rdx rcx r8 r9 s0 xmm0 xmm1 xmm2 xmm3 xmm4 xmm5 xmm6 xmm7 s8",
        "",
        16,
    ));
    t.push(row(
        "doubles do not use the integer registers",
        cat(rep(&F64, 9), rep(&I64, 2)),
        v.clone(),
        "xmm0 xmm1 xmm2 xmm3 xmm4 xmm5 xmm6 xmm7 s0 rdi rsi",
        "",
        16,
    ));

    // Returning of Values: rax (rdx), xmm0 (xmm1).
    t.push(row("returns i64", vec![], sc(&[T64]), "", "rax", 0));
    t.push(row("returns i8", vec![], sc(&[T8]), "", "rax", 0));
    t.push(row("returns pointer", vec![], sc(&[Ty::Ptr]), "", "rax", 0));
    t.push(row("returns f64", vec![], sc(&[TF64]), "", "xmm0", 0));
    t.push(row("returns f32", vec![], sc(&[TF32]), "", "xmm0", 0));
    t.push(row("returns nothing", vec![], v.clone(), "", "", 0));

    // Conv::Jai: scalars only; results past rax:rdx and xmm0:xmm1 are in the spill area, in
    // 8-byte slots after the arguments.
    t.push(jai(row(
        "jai two ints",
        vec![],
        sc(&[T64, T32]),
        "",
        "rax,rdx",
        0,
    )));
    t.push(jai(row(
        "jai three ints",
        vec![],
        sc(&[T64, T64, T64]),
        "",
        "rax,rdx+s0",
        16,
    )));
    t.push(jai(row(
        "jai three doubles",
        vec![],
        sc(&[TF64, TF64, TF64]),
        "",
        "xmm0,xmm1+s0",
        16,
    )));
    t.push(jai(row(
        "jai four mixed",
        vec![],
        sc(&[T64, TF64, T64, TF64]),
        "",
        "rax,xmm0,rdx,xmm1",
        0,
    )));
    t.push(jai(row(
        "jai mixed spills the third int",
        vec![],
        sc(&[T64, TF64, T64, T64]),
        "",
        "rax,xmm0,rdx+s0",
        16,
    )));
    t.push(jai(row(
        "jai results follow the stack arguments",
        rep(&I64, 7),
        sc(&[T64, T64, T64, T64]),
        "rdi rsi rdx rcx r8 r9 s0",
        "rax,rdx+s8",
        32,
    )));
    t.push(jai(row(
        "jai six results",
        vec![I32],
        sc(&[T64; 6]),
        "rdi",
        "rax,rdx+s0",
        32,
    )));
    t.push(jai(row(
        "jai many args",
        cat(rep(&F32, 9), rep(&I8, 7)),
        sc(&[TF32]),
        "xmm0 xmm1 xmm2 xmm3 xmm4 xmm5 xmm6 xmm7 s0 rdi rsi rdx rcx r8 r9 s8",
        "xmm0",
        16,
    )));

    // 3.2.3 classification: an aggregate of at most two eightbytes is classified per eightbyte,
    // INTEGER if any field in it is an integer, SSE if all are floating point; two SSE floats
    // in one eightbyte travel as one xmm register (modelled as an f64 access).
    let agg = |l: AggLayout| A(l);

    t.push(row(
        "i64x2",
        vec![agg(st(&[T64, T64]))],
        v.clone(),
        "i64@0=rdi,i64@8=rsi",
        "",
        0,
    ));
    t.push(row(
        "i32i64",
        vec![agg(st(&[T32, T64]))],
        v.clone(),
        "i64@0=rdi,i64@8=rsi",
        "",
        0,
    ));
    t.push(row(
        "i8i64",
        vec![agg(st(&[T8, T64]))],
        v.clone(),
        "i64@0=rdi,i64@8=rsi",
        "",
        0,
    ));
    t.push(row(
        "i16i8i32",
        vec![agg(st(&[T16, T8, T32]))],
        v.clone(),
        "i64@0=rdi",
        "",
        0,
    ));
    t.push(row(
        "f32x2",
        vec![agg(st(&[TF32, TF32]))],
        v.clone(),
        "f64@0=xmm0",
        "",
        0,
    ));
    t.push(row(
        "f32x3",
        vec![agg(st(&[TF32; 3]))],
        v.clone(),
        "f64@0=xmm0,f32@8=xmm1",
        "",
        0,
    ));
    t.push(row(
        "f32x4",
        vec![agg(st(&[TF32; 4]))],
        v.clone(),
        "f64@0=xmm0,f64@8=xmm1",
        "",
        0,
    ));
    t.push(row(
        "f64x2",
        vec![agg(st(&[TF64; 2]))],
        v.clone(),
        "f64@0=xmm0,f64@8=xmm1",
        "",
        0,
    ));
    t.push(row(
        "i64f64",
        vec![agg(st(&[T64, TF64]))],
        v.clone(),
        "i64@0=rdi,f64@8=xmm0",
        "",
        0,
    ));
    t.push(row(
        "f64i64",
        vec![agg(st(&[TF64, T64]))],
        v.clone(),
        "f64@0=xmm0,i64@8=rdi",
        "",
        0,
    ));
    t.push(row(
        "i32f32 is INTEGER",
        vec![agg(st(&[T32, TF32]))],
        v.clone(),
        "i64@0=rdi",
        "",
        0,
    ));
    t.push(row(
        "f32i32f64",
        vec![agg(st(&[TF32, T32, TF64]))],
        v.clone(),
        "i64@0=rdi,f64@8=xmm0",
        "",
        0,
    ));
    t.push(row(
        "f32x2i64",
        vec![agg(st(&[TF32, TF32, T64]))],
        v.clone(),
        "f64@0=xmm0,i64@8=rdi",
        "",
        0,
    ));
    t.push(row(
        "f64f32x2",
        vec![agg(st(&[TF64, TF32, TF32]))],
        v.clone(),
        "f64@0=xmm0,f64@8=xmm1",
        "",
        0,
    ));
    // The last eightbyte of a short aggregate is read and written only as far as it goes.
    t.push(row(
        "u8x3",
        vec![agg(st(&[T8; 3]))],
        v.clone(),
        "i64@0=rdi",
        "",
        0,
    ));
    t.push(row(
        "ai8x9",
        vec![agg(arr(T8, 9))],
        v.clone(),
        "i64@0=rdi,i8@8=rsi",
        "",
        0,
    ));
    t.push(row(
        "ai32x3",
        vec![agg(arr(T32, 3))],
        v.clone(),
        "i64@0=rdi,i32@8=rsi",
        "",
        0,
    ));
    t.push(row(
        "af32x2",
        vec![agg(arr(TF32, 2))],
        v.clone(),
        "f64@0=xmm0",
        "",
        0,
    ));
    t.push(row(
        "asmix",
        vec![agg(raw(
            16,
            4,
            &[(0, T32), (4, TF32), (8, T32), (12, TF32)],
        ))],
        v.clone(),
        "i64@0=rdi,i64@8=rsi",
        "",
        0,
    ));
    t.push(row(
        "union i32 f32",
        vec![agg(raw(4, 4, &[(0, T32), (0, TF32)]))],
        v.clone(),
        "i32@0=rdi",
        "",
        0,
    ));
    t.push(row(
        "union i64 f64",
        vec![agg(raw(8, 8, &[(0, T64), (0, TF64)]))],
        v.clone(),
        "i64@0=rdi",
        "",
        0,
    ));
    t.push(row(
        "union f32x2 i64",
        vec![agg(raw(8, 8, &[(0, TF32), (4, TF32), (0, T64)]))],
        v.clone(),
        "i64@0=rdi",
        "",
        0,
    ));
    t.push(row(
        "nested i32f32 f64",
        vec![agg(raw(16, 8, &[(0, T32), (4, TF32), (8, TF64)]))],
        v.clone(),
        "i64@0=rdi,f64@8=xmm0",
        "",
        0,
    ));
    t.push(row(
        "nested f32 pairs",
        vec![agg(arr(TF32, 4))],
        v.clone(),
        "f64@0=xmm0,f64@8=xmm1",
        "",
        0,
    ));
    t.push(row(
        "nested small ints",
        vec![agg(raw(8, 4, &[(0, T8), (2, T16), (4, T32)]))],
        v.clone(),
        "i64@0=rdi",
        "",
        0,
    ));
    t.push(row(
        "empty aggregate",
        vec![agg(raw(0, 1, &[]))],
        v.clone(),
        "",
        "",
        0,
    ));

    // Rule: an aggregate larger than two eightbytes is MEMORY: copied to the stack at the
    // larger of 8 and its alignment, its size rounded up to a multiple of 8.
    t.push(row(
        "i64x3",
        vec![agg(st(&[T64; 3]))],
        v.clone(),
        "copy(0,24,8)",
        "",
        32,
    ));
    t.push(row(
        "i64x5",
        vec![agg(st(&[T64; 5]))],
        v.clone(),
        "copy(0,40,8)",
        "",
        48,
    ));
    t.push(row(
        "f32x5",
        vec![agg(st(&[TF32; 5]))],
        v.clone(),
        "copy(0,20,8)",
        "",
        32,
    ));
    t.push(row(
        "f64x3",
        vec![agg(st(&[TF64; 3]))],
        v.clone(),
        "copy(0,24,8)",
        "",
        32,
    ));
    t.push(row(
        "f64x4",
        vec![agg(st(&[TF64; 4]))],
        v.clone(),
        "copy(0,32,8)",
        "",
        32,
    ));
    t.push(row(
        "af64x3",
        vec![agg(arr(TF64, 3))],
        v.clone(),
        "copy(0,24,8)",
        "",
        32,
    ));
    t.push(row(
        "nested big",
        vec![agg(st(&[T64, T64, TF64, TF64]))],
        v.clone(),
        "copy(0,32,8)",
        "",
        32,
    ));
    t.push(row(
        "memory leaves registers free",
        vec![agg(st(&[T64; 3])), I64, F64],
        v.clone(),
        "copy(0,24,8) rdi xmm0",
        "",
        32,
    ));
    t.push(row(
        "memory copy at its alignment",
        cat(
            rep(&I64, 7),
            vec![agg(raw(
                32,
                16,
                &[(0, T64), (8, T64), (16, T64), (24, T64)],
            ))],
        ),
        v.clone(),
        "rdi rsi rdx rcx r8 r9 s0 copy(16,32,16)",
        "",
        48,
    ));
    t.push(row(
        "memory copy at a 32-byte alignment",
        cat(
            rep(&I64, 7),
            vec![agg(raw(
                32,
                32,
                &[(0, T64), (8, T64), (16, T64), (24, T64)],
            ))],
        ),
        v.clone(),
        "rdi rsi rdx rcx r8 r9 s0 copy(32,32,32)",
        "",
        64,
    ));
    t.push(row(
        "scalar after a copy",
        cat(cat(rep(&I64, 7), vec![agg(st(&[T64; 3]))]), vec![I64]),
        v.clone(),
        "rdi rsi rdx rcx r8 r9 s0 copy(8,24,8) s32",
        "",
        48,
    ));

    // A packed member that is not at its natural alignment makes the aggregate MEMORY, however
    // small; a packed one whose members are aligned stays in registers.
    t.push(row(
        "pk i8 i32",
        vec![agg(packed(&[T8, T32]))],
        v.clone(),
        "copy(0,5,8)",
        "",
        16,
    ));
    t.push(row(
        "pk i16 i32",
        vec![agg(packed(&[T16, T32]))],
        v.clone(),
        "copy(0,6,8)",
        "",
        16,
    ));
    t.push(row(
        "pk i8 i64",
        vec![agg(packed(&[T8, T64]))],
        v.clone(),
        "copy(0,9,8)",
        "",
        16,
    ));
    t.push(row(
        "pk i8 f64",
        vec![agg(packed(&[T8, TF64]))],
        v.clone(),
        "copy(0,9,8)",
        "",
        16,
    ));
    t.push(row(
        "pk f32 f64",
        vec![agg(packed(&[TF32, TF64]))],
        v.clone(),
        "copy(0,12,8)",
        "",
        16,
    ));
    t.push(row(
        "pk i8 i64 i64",
        vec![agg(packed(&[T8, T64, T64]))],
        v.clone(),
        "copy(0,17,8)",
        "",
        32,
    ));
    t.push(row(
        "pk f32x2",
        vec![agg(packed(&[TF32, TF32]))],
        v.clone(),
        "f64@0=xmm0",
        "",
        0,
    ));
    t.push(row(
        "pk i32x2",
        vec![agg(packed(&[T32, T32]))],
        v.clone(),
        "i64@0=rdi",
        "",
        0,
    ));
    t.push(row(
        "pk i8x3",
        vec![agg(packed(&[T8; 3]))],
        v.clone(),
        "i64@0=rdi",
        "",
        0,
    ));
    t.push(row(
        "pk f64 i32",
        vec![agg(packed(&[TF64, T32]))],
        v.clone(),
        "f64@0=xmm0,i32@8=rdi",
        "",
        0,
    ));

    // An aggregate that does not fit the registers left is wholly in memory, never split; later
    // arguments still use the registers (3.2.3, "if there are no registers available ... the
    // whole argument is passed on the stack").
    t.push(row(
        "after five ints a pair goes to memory",
        cat(cat(rep(&I64, 5), vec![agg(st(&[T64; 2]))]), vec![I32]),
        v.clone(),
        "rdi rsi rdx rcx r8 copy(0,16,8) r9",
        "",
        16,
    ));
    t.push(row(
        "after seven ints a pair goes to memory",
        cat(cat(rep(&I64, 7), vec![agg(st(&[T64; 2])), F64]), vec![I32]),
        v.clone(),
        "rdi rsi rdx rcx r8 r9 s0 copy(8,16,8) xmm0 s24",
        "",
        32,
    ));
    t.push(row(
        "after eight doubles a double pair goes to memory",
        cat(cat(rep(&F64, 8), vec![agg(st(&[TF64; 2]))]), vec![I32]),
        v.clone(),
        "xmm0 xmm1 xmm2 xmm3 xmm4 xmm5 xmm6 xmm7 copy(0,16,8) rdi",
        "",
        16,
    ));
    t.push(row(
        "after seven doubles a double pair goes to memory",
        cat(cat(rep(&F64, 7), vec![agg(st(&[TF64; 2]))]), vec![F64]),
        v.clone(),
        "xmm0 xmm1 xmm2 xmm3 xmm4 xmm5 xmm6 copy(0,16,8) xmm7",
        "",
        16,
    ));
    t.push(row(
        "after eight doubles an int pair uses the integer registers",
        cat(rep(&F64, 8), vec![agg(st(&[T64; 2]))]),
        v.clone(),
        "xmm0 xmm1 xmm2 xmm3 xmm4 xmm5 xmm6 xmm7 i64@0=rdi,i64@8=rsi",
        "",
        0,
    ));
    t.push(row(
        "one int one sse takes the last of each",
        cat(rep(&I64, 5), vec![agg(st(&[T64, TF64]))]),
        v.clone(),
        "rdi rsi rdx rcx r8 i64@0=r9,f64@8=xmm0",
        "",
        0,
    ));
    t.push(row(
        "one int one sse with no int left",
        cat(rep(&I64, 6), vec![agg(st(&[T64, TF64])), F64]),
        v.clone(),
        "rdi rsi rdx rcx r8 r9 copy(0,16,8) xmm0",
        "",
        16,
    ));
    t.push(row(
        "one-piece aggregate takes the last register",
        cat(rep(&I64, 5), vec![agg(st(&[T64])), I64]),
        v.clone(),
        "rdi rsi rdx rcx r8 i64@0=r9 s0",
        "",
        16,
    ));
    t.push(row(
        "aggregates in sequence",
        vec![
            agg(st(&[T64, T64])),
            agg(st(&[T64, T64])),
            agg(st(&[T64, T64])),
            agg(st(&[T64, T64])),
        ],
        v.clone(),
        "i64@0=rdi,i64@8=rsi i64@0=rdx,i64@8=rcx i64@0=r8,i64@8=r9 copy(0,16,8)",
        "",
        16,
    ));

    // Returning of Values: eightbytes in rax, rdx / xmm0, xmm1 in order; MEMORY through the
    // hidden pointer, which is the first integer argument and comes back in rax.
    t.push(row(
        "ret i64x2",
        vec![],
        R::Agg(st(&[T64; 2])),
        "-",
        "i64@0=rax,i64@8=rdx",
        0,
    ));
    t.push(row(
        "ret f64x2",
        vec![],
        R::Agg(st(&[TF64; 2])),
        "-",
        "f64@0=xmm0,f64@8=xmm1",
        0,
    ));
    t.push(row(
        "ret i64f64",
        vec![],
        R::Agg(st(&[T64, TF64])),
        "-",
        "i64@0=rax,f64@8=xmm0",
        0,
    ));
    t.push(row(
        "ret f64i64",
        vec![],
        R::Agg(st(&[TF64, T64])),
        "-",
        "f64@0=xmm0,i64@8=rax",
        0,
    ));
    t.push(row(
        "ret f32x3",
        vec![],
        R::Agg(st(&[TF32; 3])),
        "-",
        "f64@0=xmm0,f32@8=xmm1",
        0,
    ));
    t.push(row(
        "ret f32x2",
        vec![],
        R::Agg(st(&[TF32; 2])),
        "-",
        "f64@0=xmm0",
        0,
    ));
    t.push(row(
        "ret u8x3",
        vec![],
        R::Agg(st(&[T8; 3])),
        "-",
        "i64@0=rax",
        0,
    ));
    t.push(row(
        "ret ai8x9",
        vec![],
        R::Agg(arr(T8, 9)),
        "-",
        "i64@0=rax,i8@8=rdx",
        0,
    ));
    t.push(row(
        "ret i64x3",
        vec![],
        R::Agg(st(&[T64; 3])),
        "-",
        "sret rdi->rax",
        0,
    ));
    t.push(row(
        "ret f64x3",
        vec![],
        R::Agg(st(&[TF64; 3])),
        "-",
        "sret rdi->rax",
        0,
    ));
    t.push(row(
        "ret one kilobyte",
        vec![],
        R::Agg(arr(T64, 128)),
        "-",
        "sret rdi->rax",
        0,
    ));
    t.push(row(
        "ret packed unaligned",
        vec![],
        R::Agg(packed(&[T8, T32])),
        "-",
        "sret rdi->rax",
        0,
    ));
    t.push(row(
        "ret forced sret",
        vec![],
        R::Forced(st(&[T64])),
        "-",
        "sret rdi->rax",
        0,
    ));
    t.push(row(
        "sret takes the first int register",
        vec![I32, F64],
        R::Agg(st(&[T64; 3])),
        "rsi xmm0 -",
        "sret rdi->rax",
        0,
    ));
    t.push(row(
        "sret leaves five int registers",
        rep(&I64, 6),
        R::Agg(st(&[T64; 3])),
        "rsi rdx rcx r8 r9 s0 -",
        "sret rdi->rax",
        16,
    ));
    t.push(row(
        "sret counts against an aggregate",
        cat(rep(&I64, 4), vec![agg(st(&[T64; 2]))]),
        R::Agg(st(&[T64; 3])),
        "rsi rdx rcx r8 copy(0,16,8) -",
        "sret rdi->rax",
        16,
    ));
    t.push(row(
        "register result does not take rdi",
        vec![I32],
        R::Agg(st(&[T64; 2])),
        "rdi -",
        "i64@0=rax,i64@8=rdx",
        0,
    ));

    // binary128 (Android's long double, __float128): SSE and SSEUP, one xmm register each way.
    t.push(row(
        "binary128 argument",
        vec![I32, agg(raw(16, 16, &[(0, F128)])), F64],
        v.clone(),
        "rdi f128@0=xmm0 xmm1",
        "",
        0,
    ));
    t.push(row(
        "ret binary128",
        vec![],
        R::Agg(raw(16, 16, &[(0, F128)])),
        "-",
        "f128@0=xmm0",
        0,
    ));
    t.push(row(
        "binary128 with an int is memory",
        vec![agg(raw(32, 16, &[(0, F128), (16, T64)]))],
        v.clone(),
        "copy(0,32,16)",
        "",
        32,
    ));

    // x87: a long double result is st(0); as an argument it is memory at 16 bytes.
    t.push(row(
        "ret long double",
        vec![],
        R::Agg(raw(16, 16, &[(0, F80)])),
        "-",
        "x87",
        0,
    ));
    t.push(row(
        "long double argument",
        vec![I32, agg(raw(16, 16, &[(0, F80)])), I32],
        v.clone(),
        "rdi copy(0,16,16) rsi",
        "",
        16,
    ));
    t.push(row(
        "long double argument at 16 after a slot",
        cat(rep(&I64, 7), vec![agg(raw(16, 16, &[(0, F80)]))]),
        v.clone(),
        "rdi rsi rdx rcx r8 r9 s0 copy(16,16,16)",
        "",
        32,
    ));
    t.push(row(
        "long double with an int is memory",
        vec![agg(raw(32, 16, &[(0, F80), (16, T64)]))],
        v.clone(),
        "copy(0,32,16)",
        "",
        32,
    ));
    t.push(row(
        "ret long double and an int is sret",
        vec![],
        R::Agg(raw(32, 16, &[(0, F80), (16, T64)])),
        "-",
        "sret rdi->rax",
        0,
    ));

    // 3.5.7 Variable Argument Lists: al is the number of vector registers used, at most 8.
    t.push(variadic(
        row("printf", vec![PTR, I32], v.clone(), "rdi rsi", "", 0),
        1,
        0,
    ));
    t.push(variadic(
        row(
            "printf double",
            vec![PTR, F64],
            v.clone(),
            "rdi xmm0",
            "",
            0,
        ),
        1,
        1,
    ));
    t.push(variadic(
        row(
            "printf two doubles one int",
            vec![PTR, F64, I32, F32],
            v.clone(),
            "rdi xmm0 rsi xmm1",
            "",
            0,
        ),
        1,
        2,
    ));
    t.push(variadic(
        row(
            "printf nine doubles",
            cat(vec![PTR], rep(&F64, 9)),
            v.clone(),
            "rdi xmm0 xmm1 xmm2 xmm3 xmm4 xmm5 xmm6 xmm7 s0",
            "",
            16,
        ),
        1,
        8,
    ));
    t.push(variadic(
        row(
            "printf eight ints",
            cat(vec![PTR], rep(&I64, 7)),
            v.clone(),
            "rdi rsi rdx rcx r8 r9 s0 s8",
            "",
            16,
        ),
        1,
        0,
    ));
    t.push(variadic(
        row(
            "variadic aggregate pair of doubles",
            vec![PTR, agg(st(&[TF64; 2]))],
            v.clone(),
            "rdi f64@0=xmm0,f64@8=xmm1",
            "",
            0,
        ),
        1,
        2,
    ));
    t.push(variadic(
        row(
            "variadic big aggregate",
            vec![PTR, agg(st(&[T64; 3]))],
            v.clone(),
            "rdi copy(0,24,8)",
            "",
            32,
        ),
        1,
        0,
    ));
    t.push(variadic(
        row(
            "variadic sret",
            vec![PTR, I32],
            R::Agg(st(&[T64; 3])),
            "rsi - rdx",
            "sret rdi->rax",
            0,
        ),
        1,
        0,
    ));
    t.push(variadic(
        row(
            "variadic no fixed vector",
            vec![PTR],
            v.clone(),
            "rdi",
            "",
            0,
        ),
        1,
        0,
    ));
    t.push(variadic(
        row(
            "variadic mixed aggregate",
            vec![PTR, agg(st(&[T64, TF64]))],
            v.clone(),
            "rdi i64@0=rsi,f64@8=xmm0",
            "",
            0,
        ),
        1,
        1,
    ));

    t
}
