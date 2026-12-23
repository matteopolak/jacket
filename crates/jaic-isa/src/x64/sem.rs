//! What an x86 instruction does: the operation of a table row.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Alu {
    Add,
    Sub,
    Adc,
    Sbb,
    And,
    Or,
    Xor,
    Cmp,
    Test,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShiftKind {
    Shl,
    Shr,
    Sar,
    Rol,
    Ror,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BitTest {
    Bt,
    Bts,
    Btr,
    Btc,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cond {
    E,
    Ne,
    B,
    Ae,
    Be,
    A,
    S,
    Ns,
    O,
    No,
    L,
    Ge,
    Le,
    G,
    P,
    Np,
}

/// Instruction semantics. One entry per mnemonic family in `lookup_op`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Mov,
    Movzx,
    Movsx,
    Movbe,
    Lea,
    Xchg,
    Xadd,
    Cmpxchg,
    Alu(Alu),
    Inc,
    Dec,
    Neg,
    Not,
    Shift(ShiftKind),
    Bt(BitTest),
    Bsf,
    Bsr,
    Popcnt,
    Lzcnt,
    Tzcnt,
    Bswap,
    Blsr,
    Blsi,
    Blsmsk,
    Imul,
    Mul,
    Setcc(Cond),
    Cmovcc(Cond),
    /// `nop`: no observable effect.
    Nop,
    Fence(Fence),
    Pause,
    Int3,
    SetCarry(Option<bool>),
    Rdtsc,
    Rdtscp,
    Rdrand,
    Rdseed,
    Cpuid,
    Syscall,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StrOp {
    Movs,
    Stos,
    Lods,
    Cmps,
    Scas,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rep {
    Once,
    /// Repeat `c` times.
    Count,
    /// Repeat while equal (ZF = 1).
    Repe,
    /// Repeat while not equal (ZF = 0).
    Repne,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum XOp {
    /// `div` / `idiv` (signed).
    Div(bool),
    /// `cbw` / `cwde` / `cdqe`: sign-extend the low half of the accumulator into this size.
    WidenA(Ty),
    /// `cwd` / `cdq` / `cqo`: fill d with the sign of a (operand size).
    SignFill(Ty),
    /// `shld` (true) / `shrd`.
    DoubleShift(bool),
    /// `rcl` (true) / `rcr`.
    RotateCarry(bool),
    Mulx,
    /// `adcx` (carry through CF) / `adox` (carry through OF).
    AddCarry(bool),
    Andn,
    Bextr,
    Bzhi,
    Pdep,
    Pext,
    /// `shlx` / `shrx` / `sarx`: shifts that leave the flags alone.
    ShiftX(ShiftKind),
    Rorx,
    /// `crc32d` / `crc32q`: CRC-32C into a 32-bit accumulator.
    Crc32,
    Lahf,
    Sahf,
    Xlat,
    /// Cache operations: supported prefetch hints lower architecturally; others diagnose.
    Hint,
    /// `cld` (false) / `std` (true).
    Direction(bool),
    /// `cmpxchg8b` (I32 halves) / `cmpxchg16b` (I64 halves).
    CmpxchgPair(Ty),
    Str(StrOp, Rep),
    /// `int imm8`: only `int 3` (a breakpoint) is meaningful in user code.
    Int,
    /// `xgetbv d, a, c`: read the selected XCR into high/low 32-bit halves.
    Xgetbv,
    /// `stmxcsr [mem]`: the default MXCSR (0x1f80); `ldmxcsr` is accepted and ignored.
    Stmxcsr,
    Ldmxcsr,
    /// `rdpid`: processor id 0.
    Rdpid,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KOp {
    Mov,
    Bin(Logic),
    AndNot,
    Xnor,
    Add,
    Not,
    ShiftLeft,
    ShiftRight,
    Test,
    OrTest,
    /// `kunpckbw/wd/dq`: concatenate the low halves.
    Unpack,
}

/// Lane-wise binary operations.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lane {
    Add,
    Sub,
    Mul,
    And,
    Or,
    Xor,
    AndNot,
    CmpEq,
    CmpGt,
    MinS,
    MaxS,
    MinU,
    MaxU,
    FAdd,
    FSub,
    FMul,
    FDiv,
    FMin,
    FMax,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shift {
    Left,
    Logical,
    Arith,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cvt {
    /// `cvtdq2ps`
    IntToFloat,
    /// `cvtps2dq`: round to nearest even.
    FloatToInt,
    /// `cvttps2dq`: truncate.
    FloatToIntTrunc,
}

/// Lane-wise binary operations beyond `vec::Lane`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum B2 {
    AddSatS,
    AddSatU,
    SubSatS,
    SubSatU,
    /// Unsigned rounding average.
    Avg,
    MulHiS,
    MulHiU,
    /// `pmulhrsw`: rounded high half of the signed product, scaled.
    MulHrs,
    /// `psign*`: negate, zero or keep by the sign of the second operand.
    Sign,
    /// Per-lane variable shifts and rotates.
    Shlv,
    Shrv,
    Sarv,
    Rolv,
    Rorv,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum U1 {
    Popcnt,
    Lzcnt,
    /// `rcpps`/`rcp14ps`...: computed exactly (hardware returns an approximation).
    Rcp,
    Rsqrt,
    Conflict,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FmaKind {
    Madd,
    Msub,
    Nmadd,
    Nmsub,
    /// Subtract in even lanes, add in odd lanes.
    MaddSub,
    /// Add in even lanes, subtract in odd lanes.
    MsubAdd,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sat {
    Wrap,
    Signed,
    Unsigned,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DupKind {
    /// `movddup`: the even double of each pair.
    Low64,
    /// `movshdup`: the odd float of each pair.
    OddF32,
    /// `movsldup`: the even float of each pair.
    EvenF32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AesOp {
    Enc,
    EncLast,
    Dec,
    DecLast,
    Imc,
    KeygenAssist,
}

/// Conversions between lane types. `(from, to)` lane types; integer sources and
/// destinations carry a signedness.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Conv {
    /// Integer lanes to float lanes: (from, to, unsigned).
    IntToFloat(Ty, Ty, bool),
    /// Float lanes to integer lanes: (from, to, truncate, unsigned).
    FloatToInt(Ty, Ty, bool, bool),
    /// Float to float (`cvtps2pd`, `cvtpd2ps`).
    FloatToFloat(Ty, Ty),
    /// Scalar float to float, upper lanes from the first source (`cvtss2sd`).
    ScalarFloat(Ty, Ty),
    /// General-purpose integer to lane 0 (`cvtsi2ss.q`): (to, unsigned).
    GprToScalar(Ty, bool),
    /// Lane 0 to a general-purpose integer (`cvttsd2si.q`): (from, truncate, unsigned).
    ScalarToGpr(Ty, bool, bool),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShaOp {
    Sha1Rnds4,
    Sha1Nexte,
    Sha1Msg1,
    Sha1Msg2,
    /// Two SHA-256 rounds; the implicit `xmm0` (WK) is an explicit last operand.
    Sha256Rnds2,
    Sha256Msg1,
    Sha256Msg2,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GfOp {
    /// `gf2p8mulb`: bytes multiplied modulo x^8 + x^4 + x^3 + x + 1.
    Mul,
    /// `gf2p8affineqb` / `gf2p8affineinvqb` (true: invert each byte first).
    Affine(bool),
}

/// Instruction semantics: what a mnemonic does (see `lookup_vector`). The first group is the
/// core vector set, the rest the wider SSE..AVX-512 set (`asm/simd.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VOp {
    Move,
    /// `movd` / `movq` between a vector register and a scalar (bytes moved).
    MovScalarInt(u64),
    /// `movss` / `movsd`.
    MovScalarFloat(Ty),
    /// Fill every lane of this many bytes from the source's first element.
    Broadcast(u64),
    /// (operation, lane type, scalar: only lane 0, the rest from the first source).
    Lanes(Lane, Ty, bool),
    Sqrt(Ty, bool),
    Abs(Ty),
    Shift(Shift, Ty),
    Pshufd,
    Shufps,
    CvtDq(Cvt),
    /// Sign bits of each lane of this size into a general-purpose register.
    Movmsk(u64),
    /// (index size, element size).
    Gather(u64, u64),
    Nop,

    Bin(B2, Ty),
    /// `prold`/`prorq` by an immediate: (left, lane).
    RotImm(bool, Ty),
    /// (operation, lane type, scalar: only lane 0, the rest from the first source).
    Unary(U1, Ty, bool),
    /// `roundps`/`rndscaleps` (lane, scalar).
    Round(Ty, bool),
    /// (kind, operand order 132/213/231, lane, scalar).
    Fma(FmaKind, u16, Ty, bool),
    /// Pairwise horizontal add/sub (`phaddw`, `haddps`): (subtract, saturate, lane).
    Horizontal(bool, bool, Ty),
    AddSub(Ty),
    Pmaddwd,
    Pmaddubsw,
    Psadbw,
    /// `mpsadbw`: sums of absolute differences of 4-byte groups, picked by the immediate.
    Mpsadbw,
    /// `pmadd52luq` (false) / `pmadd52huq`: 52-bit multiply, low or high half added to qwords.
    Madd52(bool),
    /// `pmuludq` / `pmuldq` (signed).
    MulEven(bool),
    /// `pdpbusd` (bytes) / `pdpwssd` (words): dot products accumulated into dword lanes.
    DotAcc(Ty),
    Phminposuw,
    /// `punpckl*`/`punpckh*`/`unpck*`: (high, lane).
    Unpack(bool, Ty),
    /// `pshufhw` (true) / `pshuflw`.
    ShufHalf(bool),
    Shufpd,
    Palignr,
    /// `alignd`/`alignq`: element-granular `palignr` across the whole vector.
    Valign(Ty),
    /// `pslldq` (true) / `psrldq`.
    ByteShift(bool),
    BlendImm(Ty),
    BlendVar(Ty),
    BlendMask(Ty),
    Pshufb,
    /// `permd`/`permps`/`permb`/`permw`/`permq`/`permpd`: (lane). `permq`/`permpd` with an
    /// immediate permute 64-bit lanes within each 256-bit half.
    Perm(Ty),
    /// `permt2*` (false) / `permi2*` (true).
    PermTwo(Ty, bool),
    /// `permilps`/`permilpd` with an immediate or a vector control.
    PermilImm(Ty),
    Perm2x128,
    /// `shufi32x4`...: 128-bit chunks from both sources (lane size for masking).
    Shuf128(Ty),
    /// Insert / extract a chunk of this many bytes (lane size for masking).
    Insert(u64, Ty),
    Extract(u64, Ty),
    Pinsr(Ty),
    Pextr(Ty),
    Insertps,
    Extractps,
    /// `movhps`/`movhpd` (true) or `movlps`/`movlpd`: 64-bit half loads and stores.
    MovHalf(bool),
    Movhlps,
    Movlhps,
    Dup(DupKind),
    /// `pmovsx*` / `pmovzx*`: (from, to, signed).
    Extend(Ty, Ty, bool),
    /// `pmov*` down-conversions: (from, to, saturation).
    Narrow(Ty, Ty, Sat),
    /// `pack*`: (from lane, unsigned saturation).
    Pack(Ty, bool),
    Cvt(Conv),
    /// `cmpps` & co. with a predicate immediate: (lane, scalar).
    FCmp(Ty, bool),
    /// AVX-512 integer compares into a mask: (lane, unsigned, fixed predicate).
    IntCmp(Ty, bool, Option<u8>),
    /// `comiss`/`ucomiss`/`comisd`/`ucomisd`.
    Comis(Ty),
    Ptest,
    /// `pcmpistri/pcmpestri/pcmpistrm/pcmpestrm`: (explicit lengths, mask result).
    Pcmpstr(bool, bool),
    /// `ptestm*` (false) / `ptestnm*` (true).
    Testm(Ty, bool),
    MaskToVec(Ty),
    VecToMask(Ty),
    BroadcastMask(Ty),
    Compress(Ty),
    Expand(Ty),
    Ternlog(Ty),
    /// `dpps` / `dppd`.
    Dp(Ty),
    /// `pclmulqdq imm` (None) or `pclmul{l,h}q{l,h}qdq` (the immediate).
    Pclmul(Option<u8>),
    Aes(AesOp),
    /// F16C `cvtph2ps` (false) / `cvtps2ph` (true).
    Half(bool),
    Sha(ShaOp),
    Gf(GfOp),
    /// `pscatter*`/`scatter*`: (index size, element size).
    Scatter(u64, u64),
    /// `pmaskmovd/q`, `maskmovps/pd`: masked load or store with a vector mask.
    MaskMov(Ty),
}

/// The operand size or lane type of an operation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ty {
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
}

impl Ty {
    /// The size in bytes.
    #[must_use]
    pub fn numeric_size(self) -> u64 {
        match self {
            Ty::I8 => 1,
            Ty::I16 => 2,
            Ty::I32 | Ty::F32 => 4,
            Ty::I64 | Ty::F64 => 8,
        }
    }
}

/// `lfence`, `sfence` and `mfence`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fence {
    Load,
    Store,
    Full,
}

/// The logical operation of `kand`, `kor` and `kxor`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Logic {
    And,
    Or,
    Xor,
}

/// An operation of any instruction group.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sem {
    Core(Op),
    Scalar(XOp),
    Mask(KOp, Ty),
    Vector(VOp),
}
