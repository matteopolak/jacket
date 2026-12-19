# Changing SIMD

Notes for changing the code behind [SIMD](../../../extensions/simd.md).

- Most operations are plain loops over `lanes` in `inline` procedures that LLVM vectorizes at `-O1` and above. Two use compiler intrinsics ([intrinsics](../../../language/intrinsics.md)): `lookup` (`byte_lookup`) and `to_bits` of a byte mask (`sign_mask`). `any`, `all` and `none` read the mask as 64-bit words, because a per-lane reduction compiled to a branch per lane.
- The interpreter runs a procedure with an `@Lanes("op")` note after its body (`splat`, `add`, `eq`, `to_bits`, ... as `ir::LaneOp::named` lists them) as one step: `Hook::Lanes` answers the call from the vectors in memory (`interp/lanes.rs`), without entering the body or charging the execution budget per lane. The lanes come from the parameter and result types, so the note names only the operation. Native code ignores the note and compiles the loop, so the body must compute exactly what the operation does; `tests/` run under `--interp` and natively to check the two agree. `crates/jaic/tests/interp_lanes.rs` checks the budget.
- New operation: write a loop over `lanes` in an `inline` procedure. Check that `-O2` vectorizes it, with `-emit_ir`, `otool -tV` or `objdump -d`. If LLVM keeps a per-lane loop or branch, reformulate it or add an intrinsic (compiler work). Add `@Lanes` when the operation is one of `ir::LaneOp`; for another, add the operation there and in `interp/lanes.rs`.
- Inside `#modify`, `$V: Type` is a variable. Use `type_info`, not `size_of(V)` or `V.T`.
