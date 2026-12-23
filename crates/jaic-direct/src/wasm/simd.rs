//! The `simd128` instructions the lowering uses: their opcode after the `0xfd` prefix and their
//! mnemonic. The vector ones are in groups by lane shape, in the order of [`Shape`].

macro_rules! simds {
    ($($name:ident = $code:literal, $text:literal;)*) => {
        /// A `simd128` instruction without an immediate.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Simd {
            $(#[doc = concat!("`", $text, "`")] $name,)*
        }

        impl Simd {
            /// The opcode after `0xfd`.
            pub fn code(self) -> u32 {
                match self {
                    $(Simd::$name => $code,)*
                }
            }

            /// The mnemonic.
            pub fn name(self) -> &'static str {
                match self {
                    $(Simd::$name => $text,)*
                }
            }
        }
    };
}

simds! {
    Swizzle = 0x0e, "i8x16.swizzle";
    SplatI8 = 0x0f, "i8x16.splat"; SplatI16 = 0x10, "i16x8.splat"; SplatI32 = 0x11, "i32x4.splat";
    SplatI64 = 0x12, "i64x2.splat"; SplatF32 = 0x13, "f32x4.splat"; SplatF64 = 0x14, "f64x2.splat";

    EqI8 = 0x23, "i8x16.eq"; NeI8 = 0x24, "i8x16.ne"; LtSI8 = 0x25, "i8x16.lt_s";
    LtUI8 = 0x26, "i8x16.lt_u"; GtSI8 = 0x27, "i8x16.gt_s"; GtUI8 = 0x28, "i8x16.gt_u";
    LeSI8 = 0x29, "i8x16.le_s"; LeUI8 = 0x2a, "i8x16.le_u"; GeSI8 = 0x2b, "i8x16.ge_s";
    GeUI8 = 0x2c, "i8x16.ge_u";
    EqI16 = 0x2d, "i16x8.eq"; NeI16 = 0x2e, "i16x8.ne"; LtSI16 = 0x2f, "i16x8.lt_s";
    LtUI16 = 0x30, "i16x8.lt_u"; GtSI16 = 0x31, "i16x8.gt_s"; GtUI16 = 0x32, "i16x8.gt_u";
    LeSI16 = 0x33, "i16x8.le_s"; LeUI16 = 0x34, "i16x8.le_u"; GeSI16 = 0x35, "i16x8.ge_s";
    GeUI16 = 0x36, "i16x8.ge_u";
    EqI32 = 0x37, "i32x4.eq"; NeI32 = 0x38, "i32x4.ne"; LtSI32 = 0x39, "i32x4.lt_s";
    LtUI32 = 0x3a, "i32x4.lt_u"; GtSI32 = 0x3b, "i32x4.gt_s"; GtUI32 = 0x3c, "i32x4.gt_u";
    LeSI32 = 0x3d, "i32x4.le_s"; LeUI32 = 0x3e, "i32x4.le_u"; GeSI32 = 0x3f, "i32x4.ge_s";
    GeUI32 = 0x40, "i32x4.ge_u";
    EqF32 = 0x41, "f32x4.eq"; NeF32 = 0x42, "f32x4.ne"; LtF32 = 0x43, "f32x4.lt";
    GtF32 = 0x44, "f32x4.gt"; LeF32 = 0x45, "f32x4.le"; GeF32 = 0x46, "f32x4.ge";
    EqF64 = 0x47, "f64x2.eq"; NeF64 = 0x48, "f64x2.ne"; LtF64 = 0x49, "f64x2.lt";
    GtF64 = 0x4a, "f64x2.gt"; LeF64 = 0x4b, "f64x2.le"; GeF64 = 0x4c, "f64x2.ge";

    Not = 0x4d, "v128.not"; And = 0x4e, "v128.and"; Or = 0x50, "v128.or"; Xor = 0x51, "v128.xor";
    Bitselect = 0x52, "v128.bitselect";
    BitmaskI8 = 0x64, "i8x16.bitmask";

    AddI8 = 0x6e, "i8x16.add"; SubI8 = 0x71, "i8x16.sub"; MinSI8 = 0x76, "i8x16.min_s";
    MinUI8 = 0x77, "i8x16.min_u"; MaxSI8 = 0x78, "i8x16.max_s"; MaxUI8 = 0x79, "i8x16.max_u";
    ShlI16 = 0x8b, "i16x8.shl"; ShrUI16 = 0x8d, "i16x8.shr_u";
    AddI16 = 0x8e, "i16x8.add"; SubI16 = 0x91, "i16x8.sub"; MulI16 = 0x95, "i16x8.mul";
    MinSI16 = 0x96, "i16x8.min_s"; MinUI16 = 0x97, "i16x8.min_u"; MaxSI16 = 0x98, "i16x8.max_s";
    MaxUI16 = 0x99, "i16x8.max_u";
    AddI32 = 0xae, "i32x4.add"; SubI32 = 0xb1, "i32x4.sub"; MulI32 = 0xb5, "i32x4.mul";
    MinSI32 = 0xb6, "i32x4.min_s"; MinUI32 = 0xb7, "i32x4.min_u"; MaxSI32 = 0xb8, "i32x4.max_s";
    MaxUI32 = 0xb9, "i32x4.max_u";
    AddI64 = 0xce, "i64x2.add"; SubI64 = 0xd1, "i64x2.sub"; MulI64 = 0xd5, "i64x2.mul";
    EqI64 = 0xd6, "i64x2.eq"; NeI64 = 0xd7, "i64x2.ne"; LtSI64 = 0xd8, "i64x2.lt_s";
    GtSI64 = 0xd9, "i64x2.gt_s"; LeSI64 = 0xda, "i64x2.le_s"; GeSI64 = 0xdb, "i64x2.ge_s";
    AddF32 = 0xe4, "f32x4.add"; SubF32 = 0xe5, "f32x4.sub"; MulF32 = 0xe6, "f32x4.mul";
    PminF32 = 0xea, "f32x4.pmin"; PmaxF32 = 0xeb, "f32x4.pmax";
    AddF64 = 0xf0, "f64x2.add"; SubF64 = 0xf1, "f64x2.sub"; MulF64 = 0xf2, "f64x2.mul";
    PminF64 = 0xf6, "f64x2.pmin"; PmaxF64 = 0xf7, "f64x2.pmax";
}

/// A `v128` access at the address on the stack.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SimdMem {
    Load,
    /// The low 4 or 8 bytes, the others zero.
    Load32,
    Load64,
    Store,
    /// Lane 0 of 32 or 64 bits.
    Store32,
    Store64,
}

impl SimdMem {
    /// The opcode after `0xfd`, the natural alignment as a power of two, and the mnemonic.
    pub fn parts(self) -> (u32, u8, &'static str) {
        match self {
            SimdMem::Load => (0x00, 4, "v128.load"),
            SimdMem::Load32 => (0x5c, 2, "v128.load32_zero"),
            SimdMem::Load64 => (0x5d, 3, "v128.load64_zero"),
            SimdMem::Store => (0x0b, 4, "v128.store"),
            SimdMem::Store32 => (0x5a, 2, "v128.store32_lane"),
            SimdMem::Store64 => (0x5b, 3, "v128.store64_lane"),
        }
    }

    /// Whether the instruction names a lane after its address.
    pub fn has_lane(self) -> bool {
        matches!(self, SimdMem::Store32 | SimdMem::Store64)
    }
}
