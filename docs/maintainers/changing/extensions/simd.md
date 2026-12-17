# Changing SIMD

Notes for changing the code behind [SIMD](../../../extensions/simd.md).

- Most operations are plain loops over `lanes` in `inline` procedures that LLVM vectorizes at `-O1` and above. Two use compiler intrinsics ([intrinsics](../../../language/intrinsics.md)): `lookup` (`byte_lookup`) and `to_bits` of a byte mask (`sign_mask`). `any`, `all` and `none` read the mask as 64-bit words, because a per-lane reduction compiled to a branch per lane.
- New operation: write a loop over `lanes` in an `inline` procedure. Check that `-O2` vectorizes it, with `-emit_ir`, `otool -tV` or `objdump -d`. If LLVM keeps a per-lane loop or branch, reformulate it or add an intrinsic (compiler work).
- Inside `#modify`, `$V: Type` is a variable. Use `type_info`, not `size_of(V)` or `V.T`.
