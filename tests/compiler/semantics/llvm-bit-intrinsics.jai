// Ours: what jaic returns for the llvm.bitreverse and llvm.bswap intrinsics
// The bit-reversing and byte-swapping `#intrinsic "llvm.*"` procedures, in Cranelift and in LLVM
// (crates/jaic-cli/tests/native/llvm_intrinsics.rs builds this with both and compares).
#import "Basic";

reverse_bits_64 :: (x: u64) -> u64 #intrinsic "llvm.bitreverse.i64";
reverse_bits_8 :: (x: u8) -> u8 #intrinsic "llvm.bitreverse.i8";
swap_bytes_32 :: (x: u32) -> u32 #intrinsic "llvm.bswap.i32";
swap_bytes_64 :: (x: u64) -> u64 #intrinsic "llvm.bswap.i64";

main :: () {
    print("%\n", reverse_bits_64(1));
    print("%\n", reverse_bits_8(0b0000_0110));
    print("%\n", swap_bytes_32(0x1122_3344));
    print("%\n", swap_bytes_64(0x0102_0304_0506_0708));
}

//= stdout
//| 9223372036854775808
//| 96
//| 1144201745
//| 578437695752307201
