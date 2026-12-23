//! The instructions, written by hand: each names what it does and which generated encodings
//! its operand layouts use.
use std::sync::LazyLock;

use super::{Enc, Instruction, Layout, Size, Sizes};

// The generated encodings, which the table names one by one.
include!("codes.rs");

/// Lane-wise and element-moving vector operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VOp {
    Add,
    Sub,
    Mul,
    Mla,
    Mls,
    CmEq,
    CmGt,
    CmGe,
    CmLe,
    CmLt,
    CmHi,
    CmHs,
    CmTst,
    SMax,
    SMin,
    UMax,
    UMin,
    AddP,
    SMaxP,
    SMinP,
    UMaxP,
    UMinP,
    SqAdd,
    UqAdd,
    SqSub,
    UqSub,
    SShl,
    UShl,
    SRShl,
    URShl,
    SAbd,
    UAbd,
    SHAdd,
    UHAdd,
    SRHAdd,
    URHAdd,
    And,
    Bic,
    Orr,
    Orn,
    Eor,
    Bsl,
    Bit,
    Bif,
    FAdd,
    FSub,
    FMul,
    FDiv,
    FMla,
    FMls,
    FMax,
    FMin,
    FMaxNm,
    FMinNm,
    FCmEq,
    FCmGe,
    FCmGt,
    FAbd,
    FAddP,
    FMaxP,
    FMinP,
    FMaxNmP,
    FMinNmP,
    Rev16,
    Rev32,
    Rev64,
    Cls,
    Clz,
    Cnt,
    Abs,
    Neg,
    SqAbs,
    SqNeg,
    Not,
    Rbit,
    /// Narrow to half the width; the flag writes the upper half.
    Xtn(bool),
    SqXtn(bool),
    UqXtn(bool),
    SqXtun(bool),
    FAbs,
    FNeg,
    FSqrt,
    /// Round to integral: to nearest, down, up, toward zero, to nearest away from zero.
    FRintN,
    FRintM,
    FRintP,
    FRintZ,
    FRintA,
    ScvtF,
    UcvtF,
    FcvtZs,
    FcvtZu,
    SShr,
    UShr,
    SSra,
    USra,
    Shl,
    Sri,
    Sli,
    Shrn(bool),
    /// Shift left into double width; signed, from the upper half.
    Shll(bool, bool),
    Uzp(bool),
    Trn(bool),
    Zip(bool),
    Ext,
    Tbl,
    Tbx,
    Dup,
    Ins,
    SMov,
    UMov,
    MovI,
    MvnI,
    AddV,
    SAddLv,
    UAddLv,
    SMaxV,
    SMinV,
    UMaxV,
    UMinV,
}

/// The widening operations of `saddl` and its family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widen {
    Add,
    Sub,
    /// The first source is already wide.
    AddWide,
    Mul,
    MulAdd,
    MulSub,
    /// Carry-less.
    Poly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sem {
    /// Subtract, set flags.
    AddSub(bool, bool),
    /// With carry: subtract, set flags.
    Carry(bool, bool),
    /// 0 `and`, 1 `orr`, 2 `eor`; invert the second operand, set flags.
    Logic(u8, bool, bool),
    /// 0 `movn`, 2 `movz`, 3 `movk`.
    MoveWide(u8),
    /// 0 `sbfm`, 1 `bfm`, 2 `ubfm`.
    Bitfield(u8),
    Extr,
    /// 0 `lsl`, 1 `lsr`, 2 `asr`, 3 `ror`, by a register.
    ShiftReg(u8),
    Div(bool),
    /// Bytes of the value, Castagnoli.
    Crc(u8, bool),
    Rbit,
    /// Reverse the bytes within groups of this many.
    Rev(u8),
    Clz,
    Cls,
    MulAdd(bool),
    /// Signed, subtract: 32 by 32 into 64.
    MulAddLong(bool, bool),
    MulHigh(bool),
    /// Compare negative (`ccmn`).
    CondCmp(bool),
    /// Invert, increment the second operand.
    CondSel(bool, bool),
    Nop,
    Barrier,
    /// Bytes, sign-extend. 0 bytes: the size says.
    Load(u8, bool),
    Store(u8),
    LoadPair(bool),
    StorePair,
    LoadAcquire(u8),
    StoreRelease(u8),
    /// Bytes (0: the size says).
    Cas(u8),
    /// 0 `add`, 1 `clr`, 2 `eor`, 3 `set`, 4 `swp`; bytes (0: the size says).
    Atomic(u8, u8),
    Prefetch,
    Vector(VOp),
    /// Signed, from the upper half.
    Widen(Widen, bool, bool),
    /// 0 `aese`, 1 `aesd`, 2 `aesmc`, 3 `aesimc`.
    Aes(u8),
    /// 0 `sha1c`, 1 `sha1p`, 2 `sha1m`, 3 `sha1h`, 4 `sha1su0`, 5 `sha1su1`.
    Sha1(u8),
    /// 0 `sha256h`, 1 `sha256h2`, 2 `sha256su0`, 3 `sha256su1`.
    Sha256(u8),
    /// 0 `sha512h`, 1 `sha512h2`, 2 `sha512su0`, 3 `sha512su1`.
    Sha512(u8),
    Rax1,
    Eor3,
    Bcax,
    Xar,
}

use Size::{B, D, H, Q, S, V1D, V2D, V2S, V4H, V4S, V8B, V8H, V16B, W, X};

const GPR_W: Sizes = Sizes::of(&[W]);
const GPR_X: Sizes = Sizes::of(&[X]);
const NONE: Sizes = Sizes::of(&[X]);
/// `b` and the other byte arrangement.
const BYTES: Sizes = Sizes::of(&[V8B, V16B]);
const BHS: Sizes = Sizes::of(&[V8B, V16B, V4H, V8H, V2S, V4S]);
const BHSD: Sizes = Sizes::of(&[V8B, V16B, V4H, V8H, V2S, V4S, V2D]);
const FLOATS: Sizes = Sizes::of(&[V2S, V4S, V2D]);
/// Across a vector: no two-element form.
const LANES: Sizes = Sizes::of(&[V8B, V16B, V4H, V8H, V4S]);
/// The narrow arrangement a widening or narrowing operation names, lower half.
const LOW: Sizes = Sizes::of(&[V8B, V4H, V2S]);
const HIGH: Sizes = Sizes::of(&[V16B, V8H, V4S]);
const ELEMENTS: Sizes = Sizes::of(&[B, H, S, D]);
const BHS_ELEMENT: Sizes = Sizes::of(&[B, H, S]);

const fn enc(layout: Layout, sizes: Sizes, code: &'static super::Code) -> Enc {
    Enc {
        layout,
        sizes,
        code,
    }
}

macro_rules! table {
    ($($name:literal $sem:expr => [$($layout:ident $sizes:expr, $code:ident);+];)*) => {
        &[$(Instruction {
            name: $name,
            sem: $sem,
            encodings: &[$(enc(Layout::$layout, $sizes, &$code)),+],
        }),*]
    };
}

use Sem as M;
use VOp as V;

/// A W and an X encoding of one layout.
macro_rules! gpr {
    ($($name:literal $sem:expr => [$($layout:ident $w:ident $x:ident),+];)*) => {
        &[$(Instruction {
            name: $name,
            sem: $sem,
            encodings: &[$(
                enc(Layout::$layout, GPR_W, &$w),
                enc(Layout::$layout, GPR_X, &$x)
            ),+],
        }),*]
    };
}

/// Every instruction, by group.
pub(super) static INSTRUCTIONS: LazyLock<Vec<&Instruction>> = LazyLock::new(|| {
    [GENERAL, MIXED, MEMORY, VECTOR]
        .into_iter()
        .flatten()
        .collect()
});

const GENERAL: &[Instruction] = gpr![
    "adds" M::AddSub(false, true) => [
        Shifted ADDS_32_ADDSUB_SHIFT ADDS_64_ADDSUB_SHIFT,
        Imm12 ADDS_32S_ADDSUB_IMM ADDS_64S_ADDSUB_IMM
    ];
    "subs" M::AddSub(true, true) => [
        Shifted SUBS_32_ADDSUB_SHIFT SUBS_64_ADDSUB_SHIFT,
        Imm12 SUBS_32S_ADDSUB_IMM SUBS_64S_ADDSUB_IMM
    ];
    "adc" M::Carry(false, false) => [R3 ADC_32_ADDSUB_CARRY ADC_64_ADDSUB_CARRY];
    "adcs" M::Carry(false, true) => [R3 ADCS_32_ADDSUB_CARRY ADCS_64_ADDSUB_CARRY];
    "sbc" M::Carry(true, false) => [R3 SBC_32_ADDSUB_CARRY SBC_64_ADDSUB_CARRY];
    "sbcs" M::Carry(true, true) => [R3 SBCS_32_ADDSUB_CARRY SBCS_64_ADDSUB_CARRY];
    "ands" M::Logic(0, false, true) => [
        Shifted ANDS_32_LOG_SHIFT ANDS_64_LOG_SHIFT,
        LogicImm ANDS_32S_LOG_IMM ANDS_64S_LOG_IMM
    ];
    "bics" M::Logic(0, true, true) => [Shifted BICS_32_LOG_SHIFT BICS_64_LOG_SHIFT];
    "eon" M::Logic(2, true, false) => [Shifted EON_32_LOG_SHIFT EON_64_LOG_SHIFT];
    "movn" M::MoveWide(0) => [MoveWide MOVN_32_MOVEWIDE MOVN_64_MOVEWIDE];
    "movz" M::MoveWide(2) => [MoveWide MOVZ_32_MOVEWIDE MOVZ_64_MOVEWIDE];
    "movk" M::MoveWide(3) => [MoveWide MOVK_32_MOVEWIDE MOVK_64_MOVEWIDE];
    "sbfm" M::Bitfield(0) => [Bitfield SBFM_32M_BITFIELD SBFM_64M_BITFIELD];
    "bfm" M::Bitfield(1) => [Bitfield BFM_32M_BITFIELD BFM_64M_BITFIELD];
    "ubfm" M::Bitfield(2) => [Bitfield UBFM_32M_BITFIELD UBFM_64M_BITFIELD];
    "extr" M::Extr => [Extr EXTR_32_EXTRACT EXTR_64_EXTRACT];
    "lsl" M::ShiftReg(0) => [R3 LSLV_32_DP_2SRC LSLV_64_DP_2SRC];
    "lsr" M::ShiftReg(1) => [R3 LSRV_32_DP_2SRC LSRV_64_DP_2SRC];
    "asr" M::ShiftReg(2) => [R3 ASRV_32_DP_2SRC ASRV_64_DP_2SRC];
    "ror" M::ShiftReg(3) => [R3 RORV_32_DP_2SRC RORV_64_DP_2SRC];
    "udiv" M::Div(false) => [R3 UDIV_32_DP_2SRC UDIV_64_DP_2SRC];
    "sdiv" M::Div(true) => [R3 SDIV_32_DP_2SRC SDIV_64_DP_2SRC];
    "madd" M::MulAdd(false) => [R4 MADD_32A_DP_3SRC MADD_64A_DP_3SRC];
    "msub" M::MulAdd(true) => [R4 MSUB_32A_DP_3SRC MSUB_64A_DP_3SRC];
    "ccmn" M::CondCmp(true) => [
        CondCmpReg CCMN_32_CONDCMP_REG CCMN_64_CONDCMP_REG,
        CondCmpImm CCMN_32_CONDCMP_IMM CCMN_64_CONDCMP_IMM
    ];
    "ccmp" M::CondCmp(false) => [
        CondCmpReg CCMP_32_CONDCMP_REG CCMP_64_CONDCMP_REG,
        CondCmpImm CCMP_32_CONDCMP_IMM CCMP_64_CONDCMP_IMM
    ];
    "csel" M::CondSel(false, false) => [CondSel CSEL_32_CONDSEL CSEL_64_CONDSEL];
    "csinc" M::CondSel(false, true) => [CondSel CSINC_32_CONDSEL CSINC_64_CONDSEL];
    "csinv" M::CondSel(true, false) => [CondSel CSINV_32_CONDSEL CSINV_64_CONDSEL];
    "csneg" M::CondSel(true, true) => [CondSel CSNEG_32_CONDSEL CSNEG_64_CONDSEL];
    "stp" M::StorePair => [Pair STP_32_LDSTPAIR_OFF STP_64_LDSTPAIR_OFF];
    "ldp" M::LoadPair(false) => [Pair LDP_32_LDSTPAIR_OFF LDP_64_LDSTPAIR_OFF];
    "cas" M::Cas(0) => [Atomic CAS_C32_COMSWAP CAS_C64_COMSWAP];
    "casl" M::Cas(0) => [Atomic CASL_C32_COMSWAP CASL_C64_COMSWAP];
    "casa" M::Cas(0) => [Atomic CASA_C32_COMSWAP CASA_C64_COMSWAP];
    "casal" M::Cas(0) => [Atomic CASAL_C32_COMSWAP CASAL_C64_COMSWAP];
    "ldadd" M::Atomic(0, 0) => [Atomic LDADD_32_MEMOP LDADD_64_MEMOP];
    "ldadda" M::Atomic(0, 0) => [Atomic LDADDA_32_MEMOP LDADDA_64_MEMOP];
    "ldaddl" M::Atomic(0, 0) => [Atomic LDADDL_32_MEMOP LDADDL_64_MEMOP];
    "ldaddal" M::Atomic(0, 0) => [Atomic LDADDAL_32_MEMOP LDADDAL_64_MEMOP];
    "ldclr" M::Atomic(1, 0) => [Atomic LDCLR_32_MEMOP LDCLR_64_MEMOP];
    "ldclra" M::Atomic(1, 0) => [Atomic LDCLRA_32_MEMOP LDCLRA_64_MEMOP];
    "ldclrl" M::Atomic(1, 0) => [Atomic LDCLRL_32_MEMOP LDCLRL_64_MEMOP];
    "ldclral" M::Atomic(1, 0) => [Atomic LDCLRAL_32_MEMOP LDCLRAL_64_MEMOP];
    "ldeor" M::Atomic(2, 0) => [Atomic LDEOR_32_MEMOP LDEOR_64_MEMOP];
    "ldeora" M::Atomic(2, 0) => [Atomic LDEORA_32_MEMOP LDEORA_64_MEMOP];
    "ldeorl" M::Atomic(2, 0) => [Atomic LDEORL_32_MEMOP LDEORL_64_MEMOP];
    "ldeoral" M::Atomic(2, 0) => [Atomic LDEORAL_32_MEMOP LDEORAL_64_MEMOP];
    "ldset" M::Atomic(3, 0) => [Atomic LDSET_32_MEMOP LDSET_64_MEMOP];
    "ldseta" M::Atomic(3, 0) => [Atomic LDSETA_32_MEMOP LDSETA_64_MEMOP];
    "ldsetl" M::Atomic(3, 0) => [Atomic LDSETL_32_MEMOP LDSETL_64_MEMOP];
    "ldsetal" M::Atomic(3, 0) => [Atomic LDSETAL_32_MEMOP LDSETAL_64_MEMOP];
    "swp" M::Atomic(4, 0) => [Atomic SWP_32_MEMOP SWP_64_MEMOP];
    "swpa" M::Atomic(4, 0) => [Atomic SWPA_32_MEMOP SWPA_64_MEMOP];
    "swpl" M::Atomic(4, 0) => [Atomic SWPL_32_MEMOP SWPL_64_MEMOP];
    "swpal" M::Atomic(4, 0) => [Atomic SWPAL_32_MEMOP SWPAL_64_MEMOP];
];

/// Instructions whose encodings are not a W and X pair, or that have a vector form under the
/// same name: there, the size says which.
const MIXED: &[Instruction] = table![
    "add" M::AddSub(false, false) => [
        Shifted GPR_W, ADD_32_ADDSUB_SHIFT; Shifted GPR_X, ADD_64_ADDSUB_SHIFT;
        Imm12 GPR_W, ADD_32_ADDSUB_IMM; Imm12 GPR_X, ADD_64_ADDSUB_IMM;
        V3 BHSD, ADD_ASIMDSAME_ONLY
    ];
    "sub" M::AddSub(true, false) => [
        Shifted GPR_W, SUB_32_ADDSUB_SHIFT; Shifted GPR_X, SUB_64_ADDSUB_SHIFT;
        Imm12 GPR_W, SUB_32_ADDSUB_IMM; Imm12 GPR_X, SUB_64_ADDSUB_IMM;
        V3 BHSD, SUB_ASIMDSAME_ONLY
    ];
    "and" M::Logic(0, false, false) => [
        Shifted GPR_W, AND_32_LOG_SHIFT; Shifted GPR_X, AND_64_LOG_SHIFT;
        LogicImm GPR_W, AND_32_LOG_IMM; LogicImm GPR_X, AND_64_LOG_IMM;
        V3 BYTES, AND_ASIMDSAME_ONLY
    ];
    "orr" M::Logic(1, false, false) => [
        Shifted GPR_W, ORR_32_LOG_SHIFT; Shifted GPR_X, ORR_64_LOG_SHIFT;
        LogicImm GPR_W, ORR_32_LOG_IMM; LogicImm GPR_X, ORR_64_LOG_IMM;
        V3 BYTES, ORR_ASIMDSAME_ONLY
    ];
    "eor" M::Logic(2, false, false) => [
        Shifted GPR_W, EOR_32_LOG_SHIFT; Shifted GPR_X, EOR_64_LOG_SHIFT;
        LogicImm GPR_W, EOR_32_LOG_IMM; LogicImm GPR_X, EOR_64_LOG_IMM;
        V3 BYTES, EOR_ASIMDSAME_ONLY
    ];
    "bic" M::Logic(0, true, false) => [
        Shifted GPR_W, BIC_32_LOG_SHIFT; Shifted GPR_X, BIC_64_LOG_SHIFT;
        V3 BYTES, BIC_ASIMDSAME_ONLY
    ];
    "orn" M::Logic(1, true, false) => [
        Shifted GPR_W, ORN_32_LOG_SHIFT; Shifted GPR_X, ORN_64_LOG_SHIFT;
        V3 BYTES, ORN_ASIMDSAME_ONLY
    ];
    "rbit" M::Rbit => [
        R2 GPR_W, RBIT_32_DP_1SRC; R2 GPR_X, RBIT_64_DP_1SRC; V2 BYTES, RBIT_ASIMDMISC_R
    ];
    "clz" M::Clz => [
        R2 GPR_W, CLZ_32_DP_1SRC; R2 GPR_X, CLZ_64_DP_1SRC; V2 BHS, CLZ_ASIMDMISC_R
    ];
    "cls" M::Cls => [
        R2 GPR_W, CLS_32_DP_1SRC; R2 GPR_X, CLS_64_DP_1SRC; V2 BHS, CLS_ASIMDMISC_R
    ];
    "rev" M::Rev(0) => [R2 GPR_W, REV_32_DP_1SRC; R2 GPR_X, REV_64_DP_1SRC];
    "rev16" M::Rev(2) => [
        R2 GPR_W, REV16_32_DP_1SRC; R2 GPR_X, REV16_64_DP_1SRC; V2 BYTES, REV16_ASIMDMISC_R
    ];
    "rev32" M::Rev(4) => [
        R2 GPR_X, REV32_64_DP_1SRC; V2 Sizes::of(&[V8B, V16B, V4H, V8H]), REV32_ASIMDMISC_R
    ];
    "smaddl" M::MulAddLong(true, false) => [R4 GPR_X, SMADDL_64WA_DP_3SRC];
    "smsubl" M::MulAddLong(true, true) => [R4 GPR_X, SMSUBL_64WA_DP_3SRC];
    "umaddl" M::MulAddLong(false, false) => [R4 GPR_X, UMADDL_64WA_DP_3SRC];
    "umsubl" M::MulAddLong(false, true) => [R4 GPR_X, UMSUBL_64WA_DP_3SRC];
    "smulh" M::MulHigh(true) => [R3 GPR_X, SMULH_64_DP_3SRC];
    "umulh" M::MulHigh(false) => [R3 GPR_X, UMULH_64_DP_3SRC];
    "crc32b" M::Crc(1, false) => [R3 GPR_W, CRC32B_32C_DP_2SRC];
    "crc32h" M::Crc(2, false) => [R3 GPR_W, CRC32H_32C_DP_2SRC];
    "crc32w" M::Crc(4, false) => [R3 GPR_W, CRC32W_32C_DP_2SRC];
    "crc32x" M::Crc(8, false) => [R3 GPR_X, CRC32X_64C_DP_2SRC];
    "crc32cb" M::Crc(1, true) => [R3 GPR_W, CRC32CB_32C_DP_2SRC];
    "crc32ch" M::Crc(2, true) => [R3 GPR_W, CRC32CH_32C_DP_2SRC];
    "crc32cw" M::Crc(4, true) => [R3 GPR_W, CRC32CW_32C_DP_2SRC];
    "crc32cx" M::Crc(8, true) => [R3 GPR_X, CRC32CX_64C_DP_2SRC];
    "nop" M::Nop => [None NONE, NOP_HI_HINTS];
    "yield" M::Nop => [None NONE, YIELD_HI_HINTS];
    "dmb" M::Barrier => [Barrier NONE, DMB_BO_BARRIERS];
    "dsb" M::Barrier => [Barrier NONE, DSB_BO_BARRIERS];
    "isb" M::Barrier => [None NONE, ISB_BI_BARRIERS];
    "prfm" M::Prefetch => [Prefetch NONE, PRFM_P_LDST_POS];
];

const MEMORY: &[Instruction] = table![
    "ldr" M::Load(0, false) => [
        MemScaled GPR_W, LDR_32_LDST_POS; MemScaled GPR_X, LDR_64_LDST_POS;
        MemScaled Sizes::of(&[B]), LDR_B_LDST_POS; MemScaled Sizes::of(&[H]), LDR_H_LDST_POS;
        MemScaled Sizes::of(&[S]), LDR_S_LDST_POS; MemScaled Sizes::of(&[D]), LDR_D_LDST_POS;
        MemScaled Sizes::of(&[Q]), LDR_Q_LDST_POS;
        MemUnscaled GPR_W, LDUR_32_LDST_UNSCALED; MemUnscaled GPR_X, LDUR_64_LDST_UNSCALED;
        MemUnscaled Sizes::of(&[B]), LDUR_B_LDST_UNSCALED;
        MemUnscaled Sizes::of(&[H]), LDUR_H_LDST_UNSCALED;
        MemUnscaled Sizes::of(&[S]), LDUR_S_LDST_UNSCALED;
        MemUnscaled Sizes::of(&[D]), LDUR_D_LDST_UNSCALED;
        MemUnscaled Sizes::of(&[Q]), LDUR_Q_LDST_UNSCALED;
        MemRegister GPR_W, LDR_32_LDST_REGOFF; MemRegister GPR_X, LDR_64_LDST_REGOFF;
        MemRegister Sizes::of(&[B]), LDR_BL_LDST_REGOFF;
        MemRegister Sizes::of(&[H]), LDR_H_LDST_REGOFF;
        MemRegister Sizes::of(&[S]), LDR_S_LDST_REGOFF;
        MemRegister Sizes::of(&[D]), LDR_D_LDST_REGOFF;
        MemRegister Sizes::of(&[Q]), LDR_Q_LDST_REGOFF
    ];
    "str" M::Store(0) => [
        MemScaled GPR_W, STR_32_LDST_POS; MemScaled GPR_X, STR_64_LDST_POS;
        MemScaled Sizes::of(&[B]), STR_B_LDST_POS; MemScaled Sizes::of(&[H]), STR_H_LDST_POS;
        MemScaled Sizes::of(&[S]), STR_S_LDST_POS; MemScaled Sizes::of(&[D]), STR_D_LDST_POS;
        MemScaled Sizes::of(&[Q]), STR_Q_LDST_POS;
        MemUnscaled GPR_W, STUR_32_LDST_UNSCALED; MemUnscaled GPR_X, STUR_64_LDST_UNSCALED;
        MemUnscaled Sizes::of(&[B]), STUR_B_LDST_UNSCALED;
        MemUnscaled Sizes::of(&[H]), STUR_H_LDST_UNSCALED;
        MemUnscaled Sizes::of(&[S]), STUR_S_LDST_UNSCALED;
        MemUnscaled Sizes::of(&[D]), STUR_D_LDST_UNSCALED;
        MemUnscaled Sizes::of(&[Q]), STUR_Q_LDST_UNSCALED;
        MemRegister GPR_W, STR_32_LDST_REGOFF; MemRegister GPR_X, STR_64_LDST_REGOFF;
        MemRegister Sizes::of(&[B]), STR_BL_LDST_REGOFF;
        MemRegister Sizes::of(&[H]), STR_H_LDST_REGOFF;
        MemRegister Sizes::of(&[S]), STR_S_LDST_REGOFF;
        MemRegister Sizes::of(&[D]), STR_D_LDST_REGOFF;
        MemRegister Sizes::of(&[Q]), STR_Q_LDST_REGOFF
    ];
    "ldrb" M::Load(1, false) => [
        MemScaled GPR_W, LDRB_32_LDST_POS; MemUnscaled GPR_W, LDURB_32_LDST_UNSCALED;
        MemRegister GPR_W, LDRB_32BL_LDST_REGOFF
    ];
    "ldrh" M::Load(2, false) => [
        MemScaled GPR_W, LDRH_32_LDST_POS; MemUnscaled GPR_W, LDURH_32_LDST_UNSCALED;
        MemRegister GPR_W, LDRH_32_LDST_REGOFF
    ];
    "strb" M::Store(1) => [
        MemScaled GPR_W, STRB_32_LDST_POS; MemUnscaled GPR_W, STURB_32_LDST_UNSCALED;
        MemRegister GPR_W, STRB_32BL_LDST_REGOFF
    ];
    "strh" M::Store(2) => [
        MemScaled GPR_W, STRH_32_LDST_POS; MemUnscaled GPR_W, STURH_32_LDST_UNSCALED;
        MemRegister GPR_W, STRH_32_LDST_REGOFF
    ];
    "ldrsb" M::Load(1, true) => [
        MemScaled GPR_W, LDRSB_32_LDST_POS; MemScaled GPR_X, LDRSB_64_LDST_POS;
        MemUnscaled GPR_W, LDURSB_32_LDST_UNSCALED; MemUnscaled GPR_X, LDURSB_64_LDST_UNSCALED;
        MemRegister GPR_W, LDRSB_32BL_LDST_REGOFF; MemRegister GPR_X, LDRSB_64BL_LDST_REGOFF
    ];
    "ldrsh" M::Load(2, true) => [
        MemScaled GPR_W, LDRSH_32_LDST_POS; MemScaled GPR_X, LDRSH_64_LDST_POS;
        MemUnscaled GPR_W, LDURSH_32_LDST_UNSCALED; MemUnscaled GPR_X, LDURSH_64_LDST_UNSCALED;
        MemRegister GPR_W, LDRSH_32_LDST_REGOFF; MemRegister GPR_X, LDRSH_64_LDST_REGOFF
    ];
    "ldrsw" M::Load(4, true) => [
        MemScaled GPR_X, LDRSW_64_LDST_POS; MemUnscaled GPR_X, LDURSW_64_LDST_UNSCALED;
        MemRegister GPR_X, LDRSW_64_LDST_REGOFF
    ];
    "ldpsw" M::LoadPair(true) => [Pair GPR_X, LDPSW_64_LDSTPAIR_OFF];
    "ldpv" M::LoadPair(false) => [
        Pair Sizes::of(&[S]), LDP_S_LDSTPAIR_OFF; Pair Sizes::of(&[D]), LDP_D_LDSTPAIR_OFF;
        Pair Sizes::of(&[Q]), LDP_Q_LDSTPAIR_OFF
    ];
    "stpv" M::StorePair => [
        Pair Sizes::of(&[S]), STP_S_LDSTPAIR_OFF; Pair Sizes::of(&[D]), STP_D_LDSTPAIR_OFF;
        Pair Sizes::of(&[Q]), STP_Q_LDSTPAIR_OFF
    ];
    "ldar" M::LoadAcquire(0) => [
        MemBase GPR_W, LDAR_LR32_LDSTORD; MemBase GPR_X, LDAR_LR64_LDSTORD
    ];
    "ldarb" M::LoadAcquire(1) => [MemBase GPR_W, LDARB_LR32_LDSTORD];
    "ldarh" M::LoadAcquire(2) => [MemBase GPR_W, LDARH_LR32_LDSTORD];
    "stlr" M::StoreRelease(0) => [
        MemBase GPR_W, STLR_SL32_LDSTORD; MemBase GPR_X, STLR_SL64_LDSTORD
    ];
    "stlrb" M::StoreRelease(1) => [MemBase GPR_W, STLRB_SL32_LDSTORD];
    "stlrh" M::StoreRelease(2) => [MemBase GPR_W, STLRH_SL32_LDSTORD];
    "casb" M::Cas(1) => [Atomic GPR_W, CASB_C32_COMSWAP];
    "caslb" M::Cas(1) => [Atomic GPR_W, CASLB_C32_COMSWAP];
    "casab" M::Cas(1) => [Atomic GPR_W, CASAB_C32_COMSWAP];
    "casalb" M::Cas(1) => [Atomic GPR_W, CASALB_C32_COMSWAP];
    "cash" M::Cas(2) => [Atomic GPR_W, CASH_C32_COMSWAP];
    "caslh" M::Cas(2) => [Atomic GPR_W, CASLH_C32_COMSWAP];
    "casah" M::Cas(2) => [Atomic GPR_W, CASAH_C32_COMSWAP];
    "casalh" M::Cas(2) => [Atomic GPR_W, CASALH_C32_COMSWAP];
    "ldaddb" M::Atomic(0, 1) => [Atomic GPR_W, LDADDB_32_MEMOP];
    "ldaddalb" M::Atomic(0, 1) => [Atomic GPR_W, LDADDALB_32_MEMOP];
    "ldaddh" M::Atomic(0, 2) => [Atomic GPR_W, LDADDH_32_MEMOP];
    "ldaddalh" M::Atomic(0, 2) => [Atomic GPR_W, LDADDALH_32_MEMOP];
    "ldclrb" M::Atomic(1, 1) => [Atomic GPR_W, LDCLRB_32_MEMOP];
    "ldclralb" M::Atomic(1, 1) => [Atomic GPR_W, LDCLRALB_32_MEMOP];
    "ldclrh" M::Atomic(1, 2) => [Atomic GPR_W, LDCLRH_32_MEMOP];
    "ldclralh" M::Atomic(1, 2) => [Atomic GPR_W, LDCLRALH_32_MEMOP];
    "ldeorb" M::Atomic(2, 1) => [Atomic GPR_W, LDEORB_32_MEMOP];
    "ldeoralb" M::Atomic(2, 1) => [Atomic GPR_W, LDEORALB_32_MEMOP];
    "ldeorh" M::Atomic(2, 2) => [Atomic GPR_W, LDEORH_32_MEMOP];
    "ldeoralh" M::Atomic(2, 2) => [Atomic GPR_W, LDEORALH_32_MEMOP];
    "ldsetb" M::Atomic(3, 1) => [Atomic GPR_W, LDSETB_32_MEMOP];
    "ldsetalb" M::Atomic(3, 1) => [Atomic GPR_W, LDSETALB_32_MEMOP];
    "ldseth" M::Atomic(3, 2) => [Atomic GPR_W, LDSETH_32_MEMOP];
    "ldsetalh" M::Atomic(3, 2) => [Atomic GPR_W, LDSETALH_32_MEMOP];
    "swpb" M::Atomic(4, 1) => [Atomic GPR_W, SWPB_32_MEMOP];
    "swpalb" M::Atomic(4, 1) => [Atomic GPR_W, SWPALB_32_MEMOP];
    "swph" M::Atomic(4, 2) => [Atomic GPR_W, SWPH_32_MEMOP];
    "swpalh" M::Atomic(4, 2) => [Atomic GPR_W, SWPALH_32_MEMOP];
    "ldaddab" M::Atomic(0, 1) => [Atomic GPR_W, LDADDAB_32_MEMOP];
    "ldaddah" M::Atomic(0, 2) => [Atomic GPR_W, LDADDAH_32_MEMOP];
    "ldaddlb" M::Atomic(0, 1) => [Atomic GPR_W, LDADDLB_32_MEMOP];
    "ldaddlh" M::Atomic(0, 2) => [Atomic GPR_W, LDADDLH_32_MEMOP];
    "ldclrab" M::Atomic(1, 1) => [Atomic GPR_W, LDCLRAB_32_MEMOP];
    "ldclrah" M::Atomic(1, 2) => [Atomic GPR_W, LDCLRAH_32_MEMOP];
    "ldclrlb" M::Atomic(1, 1) => [Atomic GPR_W, LDCLRLB_32_MEMOP];
    "ldclrlh" M::Atomic(1, 2) => [Atomic GPR_W, LDCLRLH_32_MEMOP];
    "ldeorab" M::Atomic(2, 1) => [Atomic GPR_W, LDEORAB_32_MEMOP];
    "ldeorah" M::Atomic(2, 2) => [Atomic GPR_W, LDEORAH_32_MEMOP];
    "ldeorlb" M::Atomic(2, 1) => [Atomic GPR_W, LDEORLB_32_MEMOP];
    "ldeorlh" M::Atomic(2, 2) => [Atomic GPR_W, LDEORLH_32_MEMOP];
    "ldsetab" M::Atomic(3, 1) => [Atomic GPR_W, LDSETAB_32_MEMOP];
    "ldsetah" M::Atomic(3, 2) => [Atomic GPR_W, LDSETAH_32_MEMOP];
    "ldsetlb" M::Atomic(3, 1) => [Atomic GPR_W, LDSETLB_32_MEMOP];
    "ldsetlh" M::Atomic(3, 2) => [Atomic GPR_W, LDSETLH_32_MEMOP];
    "swpab" M::Atomic(4, 1) => [Atomic GPR_W, SWPAB_32_MEMOP];
    "swpah" M::Atomic(4, 2) => [Atomic GPR_W, SWPAH_32_MEMOP];
    "swplb" M::Atomic(4, 1) => [Atomic GPR_W, SWPLB_32_MEMOP];
    "swplh" M::Atomic(4, 2) => [Atomic GPR_W, SWPLH_32_MEMOP];
];

const VECTOR: &[Instruction] = table![
    "shadd" M::Vector(V::SHAdd) => [V3 BHS, SHADD_ASIMDSAME_ONLY];
    "uhadd" M::Vector(V::UHAdd) => [V3 BHS, UHADD_ASIMDSAME_ONLY];
    "srhadd" M::Vector(V::SRHAdd) => [V3 BHS, SRHADD_ASIMDSAME_ONLY];
    "urhadd" M::Vector(V::URHAdd) => [V3 BHS, URHADD_ASIMDSAME_ONLY];
    "sqadd" M::Vector(V::SqAdd) => [V3 BHSD, SQADD_ASIMDSAME_ONLY];
    "uqadd" M::Vector(V::UqAdd) => [V3 BHSD, UQADD_ASIMDSAME_ONLY];
    "sqsub" M::Vector(V::SqSub) => [V3 BHSD, SQSUB_ASIMDSAME_ONLY];
    "uqsub" M::Vector(V::UqSub) => [V3 BHSD, UQSUB_ASIMDSAME_ONLY];
    "cmgt" M::Vector(V::CmGt) => [V3 BHSD, CMGT_ASIMDSAME_ONLY; V2 BHSD, CMGT_ASIMDMISC_Z];
    "cmge" M::Vector(V::CmGe) => [V3 BHSD, CMGE_ASIMDSAME_ONLY; V2 BHSD, CMGE_ASIMDMISC_Z];
    "cmeq" M::Vector(V::CmEq) => [V3 BHSD, CMEQ_ASIMDSAME_ONLY; V2 BHSD, CMEQ_ASIMDMISC_Z];
    "cmle" M::Vector(V::CmLe) => [V2 BHSD, CMLE_ASIMDMISC_Z];
    "cmlt" M::Vector(V::CmLt) => [V2 BHSD, CMLT_ASIMDMISC_Z];
    "cmhi" M::Vector(V::CmHi) => [V3 BHSD, CMHI_ASIMDSAME_ONLY];
    "cmhs" M::Vector(V::CmHs) => [V3 BHSD, CMHS_ASIMDSAME_ONLY];
    "cmtst" M::Vector(V::CmTst) => [V3 BHSD, CMTST_ASIMDSAME_ONLY];
    "sshl" M::Vector(V::SShl) => [V3 BHSD, SSHL_ASIMDSAME_ONLY];
    "ushl" M::Vector(V::UShl) => [V3 BHSD, USHL_ASIMDSAME_ONLY];
    "srshl" M::Vector(V::SRShl) => [V3 BHSD, SRSHL_ASIMDSAME_ONLY];
    "urshl" M::Vector(V::URShl) => [V3 BHSD, URSHL_ASIMDSAME_ONLY];
    "smax" M::Vector(V::SMax) => [V3 BHS, SMAX_ASIMDSAME_ONLY];
    "smin" M::Vector(V::SMin) => [V3 BHS, SMIN_ASIMDSAME_ONLY];
    "umax" M::Vector(V::UMax) => [V3 BHS, UMAX_ASIMDSAME_ONLY];
    "umin" M::Vector(V::UMin) => [V3 BHS, UMIN_ASIMDSAME_ONLY];
    "sabd" M::Vector(V::SAbd) => [V3 BHS, SABD_ASIMDSAME_ONLY];
    "uabd" M::Vector(V::UAbd) => [V3 BHS, UABD_ASIMDSAME_ONLY];
    "mul" M::Vector(V::Mul) => [V3 BHS, MUL_ASIMDSAME_ONLY];
    "mla" M::Vector(V::Mla) => [V3 BHS, MLA_ASIMDSAME_ONLY];
    "addp" M::Vector(V::AddP) => [V3 BHSD, ADDP_ASIMDSAME_ONLY];
    "smaxp" M::Vector(V::SMaxP) => [V3 BHS, SMAXP_ASIMDSAME_ONLY];
    "sminp" M::Vector(V::SMinP) => [V3 BHS, SMINP_ASIMDSAME_ONLY];
    "umaxp" M::Vector(V::UMaxP) => [V3 BHS, UMAXP_ASIMDSAME_ONLY];
    "uminp" M::Vector(V::UMinP) => [V3 BHS, UMINP_ASIMDSAME_ONLY];
    "bsl" M::Vector(V::Bsl) => [V3 BYTES, BSL_ASIMDSAME_ONLY];
    "bit" M::Vector(V::Bit) => [V3 BYTES, BIT_ASIMDSAME_ONLY];
    "bif" M::Vector(V::Bif) => [V3 BYTES, BIF_ASIMDSAME_ONLY];
    "fadd" M::Vector(V::FAdd) => [V3 FLOATS, FADD_ASIMDSAME_ONLY];
    "fsub" M::Vector(V::FSub) => [V3 FLOATS, FSUB_ASIMDSAME_ONLY];
    "fmul" M::Vector(V::FMul) => [V3 FLOATS, FMUL_ASIMDSAME_ONLY];
    "fdiv" M::Vector(V::FDiv) => [V3 FLOATS, FDIV_ASIMDSAME_ONLY];
    "fmla" M::Vector(V::FMla) => [V3 FLOATS, FMLA_ASIMDSAME_ONLY];
    "fmls" M::Vector(V::FMls) => [V3 FLOATS, FMLS_ASIMDSAME_ONLY];
    "fmax" M::Vector(V::FMax) => [V3 FLOATS, FMAX_ASIMDSAME_ONLY];
    "fmin" M::Vector(V::FMin) => [V3 FLOATS, FMIN_ASIMDSAME_ONLY];
    "fmaxnm" M::Vector(V::FMaxNm) => [V3 FLOATS, FMAXNM_ASIMDSAME_ONLY];
    "fminnm" M::Vector(V::FMinNm) => [V3 FLOATS, FMINNM_ASIMDSAME_ONLY];
    "fcmeq" M::Vector(V::FCmEq) => [V3 FLOATS, FCMEQ_ASIMDSAME_ONLY];
    "fcmge" M::Vector(V::FCmGe) => [V3 FLOATS, FCMGE_ASIMDSAME_ONLY];
    "fcmgt" M::Vector(V::FCmGt) => [V3 FLOATS, FCMGT_ASIMDSAME_ONLY];
    "fabd" M::Vector(V::FAbd) => [V3 FLOATS, FABD_ASIMDSAME_ONLY];
    "faddp" M::Vector(V::FAddP) => [V3 FLOATS, FADDP_ASIMDSAME_ONLY];
    "fmaxp" M::Vector(V::FMaxP) => [V3 FLOATS, FMAXP_ASIMDSAME_ONLY];
    "fminp" M::Vector(V::FMinP) => [V3 FLOATS, FMINP_ASIMDSAME_ONLY];
    "fmaxnmp" M::Vector(V::FMaxNmP) => [V3 FLOATS, FMAXNMP_ASIMDSAME_ONLY];
    "fminnmp" M::Vector(V::FMinNmP) => [V3 FLOATS, FMINNMP_ASIMDSAME_ONLY];
    "rev64" M::Vector(V::Rev64) => [V2 BHS, REV64_ASIMDMISC_R];
    "cnt" M::Vector(V::Cnt) => [V2 BYTES, CNT_ASIMDMISC_R];
    "abs" M::Vector(V::Abs) => [V2 BHSD, ABS_ASIMDMISC_R];
    "neg" M::Vector(V::Neg) => [V2 BHSD, NEG_ASIMDMISC_R];
    "sqabs" M::Vector(V::SqAbs) => [V2 BHSD, SQABS_ASIMDMISC_R];
    "sqneg" M::Vector(V::SqNeg) => [V2 BHSD, SQNEG_ASIMDMISC_R];
    "not" M::Vector(V::Not) => [V2 BYTES, NOT_ASIMDMISC_R];
    "xtn" M::Vector(V::Xtn(false)) => [V2 LOW, XTN_ASIMDMISC_N];
    "xtn2" M::Vector(V::Xtn(true)) => [V2 HIGH, XTN_ASIMDMISC_N];
    "sqxtn" M::Vector(V::SqXtn(false)) => [V2 LOW, SQXTN_ASIMDMISC_N];
    "sqxtn2" M::Vector(V::SqXtn(true)) => [V2 HIGH, SQXTN_ASIMDMISC_N];
    "uqxtn" M::Vector(V::UqXtn(false)) => [V2 LOW, UQXTN_ASIMDMISC_N];
    "uqxtn2" M::Vector(V::UqXtn(true)) => [V2 HIGH, UQXTN_ASIMDMISC_N];
    "sqxtun" M::Vector(V::SqXtun(false)) => [V2 LOW, SQXTUN_ASIMDMISC_N];
    "sqxtun2" M::Vector(V::SqXtun(true)) => [V2 HIGH, SQXTUN_ASIMDMISC_N];
    "fabs" M::Vector(V::FAbs) => [V2 FLOATS, FABS_ASIMDMISC_R];
    "fneg" M::Vector(V::FNeg) => [V2 FLOATS, FNEG_ASIMDMISC_R];
    "fsqrt" M::Vector(V::FSqrt) => [V2 FLOATS, FSQRT_ASIMDMISC_R];
    "frintn" M::Vector(V::FRintN) => [V2 FLOATS, FRINTN_ASIMDMISC_R];
    "frintm" M::Vector(V::FRintM) => [V2 FLOATS, FRINTM_ASIMDMISC_R];
    "frintp" M::Vector(V::FRintP) => [V2 FLOATS, FRINTP_ASIMDMISC_R];
    "frintz" M::Vector(V::FRintZ) => [V2 FLOATS, FRINTZ_ASIMDMISC_R];
    "frinta" M::Vector(V::FRintA) => [V2 FLOATS, FRINTA_ASIMDMISC_R];
    "scvtf" M::Vector(V::ScvtF) => [V2 FLOATS, SCVTF_ASIMDMISC_R];
    "ucvtf" M::Vector(V::UcvtF) => [V2 FLOATS, UCVTF_ASIMDMISC_R];
    "fcvtzs" M::Vector(V::FcvtZs) => [V2 FLOATS, FCVTZS_ASIMDMISC_R];
    "fcvtzu" M::Vector(V::FcvtZu) => [V2 FLOATS, FCVTZU_ASIMDMISC_R];
    "sshr" M::Vector(V::SShr) => [ShiftRight BHSD, SSHR_ASIMDSHF_R];
    "ushr" M::Vector(V::UShr) => [ShiftRight BHSD, USHR_ASIMDSHF_R];
    "ssra" M::Vector(V::SSra) => [ShiftRight BHSD, SSRA_ASIMDSHF_R];
    "usra" M::Vector(V::USra) => [ShiftRight BHSD, USRA_ASIMDSHF_R];
    "sri" M::Vector(V::Sri) => [ShiftRight BHSD, SRI_ASIMDSHF_R];
    "shl" M::Vector(V::Shl) => [ShiftLeft BHSD, SHL_ASIMDSHF_R];
    "sli" M::Vector(V::Sli) => [ShiftLeft BHSD, SLI_ASIMDSHF_R];
    "shrn" M::Vector(V::Shrn(false)) => [ShiftRight LOW, SHRN_ASIMDSHF_N];
    "shrn2" M::Vector(V::Shrn(true)) => [ShiftRight HIGH, SHRN_ASIMDSHF_N];
    "sshll" M::Vector(V::Shll(true, false)) => [ShiftLeft LOW, SSHLL_ASIMDSHF_L];
    "sshll2" M::Vector(V::Shll(true, true)) => [ShiftLeft HIGH, SSHLL_ASIMDSHF_L];
    "ushll" M::Vector(V::Shll(false, false)) => [ShiftLeft LOW, USHLL_ASIMDSHF_L];
    "ushll2" M::Vector(V::Shll(false, true)) => [ShiftLeft HIGH, USHLL_ASIMDSHF_L];
    "uzp1" M::Vector(V::Uzp(false)) => [V3 BHSD, UZP1_ASIMDPERM_ONLY];
    "uzp2" M::Vector(V::Uzp(true)) => [V3 BHSD, UZP2_ASIMDPERM_ONLY];
    "trn1" M::Vector(V::Trn(false)) => [V3 BHSD, TRN1_ASIMDPERM_ONLY];
    "trn2" M::Vector(V::Trn(true)) => [V3 BHSD, TRN2_ASIMDPERM_ONLY];
    "zip1" M::Vector(V::Zip(false)) => [V3 BHSD, ZIP1_ASIMDPERM_ONLY];
    "zip2" M::Vector(V::Zip(true)) => [V3 BHSD, ZIP2_ASIMDPERM_ONLY];
    "ext" M::Vector(V::Ext) => [Ext BYTES, EXT_ASIMDEXT_ONLY];
    "tbl" M::Vector(V::Tbl) => [
        Table1 BYTES, TBL_ASIMDTBL_L1_1; Table2 BYTES, TBL_ASIMDTBL_L2_2;
        Table3 BYTES, TBL_ASIMDTBL_L3_3; Table4 BYTES, TBL_ASIMDTBL_L4_4
    ];
    "tbx" M::Vector(V::Tbx) => [
        Table1 BYTES, TBX_ASIMDTBL_L1_1; Table2 BYTES, TBX_ASIMDTBL_L2_2;
        Table3 BYTES, TBX_ASIMDTBL_L3_3; Table4 BYTES, TBX_ASIMDTBL_L4_4
    ];
    "dup" M::Vector(V::Dup) => [
        DupElement BHSD, DUP_ASIMDINS_DV_V; DupGpr BHSD, DUP_ASIMDINS_DR_R
    ];
    "ins" M::Vector(V::Ins) => [
        InsertGpr ELEMENTS, INS_ASIMDINS_IR_R; InsertElement ELEMENTS, INS_ASIMDINS_IV_V
    ];
    "umov" M::Vector(V::UMov) => [
        MoveElement BHS_ELEMENT, UMOV_ASIMDINS_W_W; MoveElement Sizes::of(&[D]), UMOV_ASIMDINS_X_X
    ];
    "smov" M::Vector(V::SMov) => [
        MoveElement Sizes::of(&[B, H]), SMOV_ASIMDINS_W_W;
        MoveElement Sizes::of(&[S]), SMOV_ASIMDINS_X_X
    ];
    "movi" M::Vector(V::MovI) => [
        MoveImm BYTES, MOVI_ASIMDIMM_N_B; MoveImm Sizes::of(&[V4H, V8H]), MOVI_ASIMDIMM_L_HL;
        MoveImm Sizes::of(&[V2S, V4S]), MOVI_ASIMDIMM_L_SL
    ];
    "mvni" M::Vector(V::MvnI) => [
        MoveImm Sizes::of(&[V4H, V8H]), MVNI_ASIMDIMM_L_HL;
        MoveImm Sizes::of(&[V2S, V4S]), MVNI_ASIMDIMM_L_SL
    ];
    "addv" M::Vector(V::AddV) => [Across LANES, ADDV_ASIMDALL_ONLY];
    "saddlv" M::Vector(V::SAddLv) => [Across LANES, SADDLV_ASIMDALL_ONLY];
    "uaddlv" M::Vector(V::UAddLv) => [Across LANES, UADDLV_ASIMDALL_ONLY];
    "smaxv" M::Vector(V::SMaxV) => [Across LANES, SMAXV_ASIMDALL_ONLY];
    "sminv" M::Vector(V::SMinV) => [Across LANES, SMINV_ASIMDALL_ONLY];
    "umaxv" M::Vector(V::UMaxV) => [Across LANES, UMAXV_ASIMDALL_ONLY];
    "uminv" M::Vector(V::UMinV) => [Across LANES, UMINV_ASIMDALL_ONLY];
    "saddl" M::Widen(Widen::Add, true, false) => [V3 LOW, SADDL_ASIMDDIFF_L];
    "saddl2" M::Widen(Widen::Add, true, true) => [V3 HIGH, SADDL_ASIMDDIFF_L];
    "uaddl" M::Widen(Widen::Add, false, false) => [V3 LOW, UADDL_ASIMDDIFF_L];
    "uaddl2" M::Widen(Widen::Add, false, true) => [V3 HIGH, UADDL_ASIMDDIFF_L];
    "ssubl" M::Widen(Widen::Sub, true, false) => [V3 LOW, SSUBL_ASIMDDIFF_L];
    "ssubl2" M::Widen(Widen::Sub, true, true) => [V3 HIGH, SSUBL_ASIMDDIFF_L];
    "usubl" M::Widen(Widen::Sub, false, false) => [V3 LOW, USUBL_ASIMDDIFF_L];
    "usubl2" M::Widen(Widen::Sub, false, true) => [V3 HIGH, USUBL_ASIMDDIFF_L];
    "saddw" M::Widen(Widen::AddWide, true, false) => [V3 LOW, SADDW_ASIMDDIFF_W];
    "saddw2" M::Widen(Widen::AddWide, true, true) => [V3 HIGH, SADDW_ASIMDDIFF_W];
    "uaddw" M::Widen(Widen::AddWide, false, false) => [V3 LOW, UADDW_ASIMDDIFF_W];
    "uaddw2" M::Widen(Widen::AddWide, false, true) => [V3 HIGH, UADDW_ASIMDDIFF_W];
    "smull" M::Widen(Widen::Mul, true, false) => [V3 LOW, SMULL_ASIMDDIFF_L];
    "smull2" M::Widen(Widen::Mul, true, true) => [V3 HIGH, SMULL_ASIMDDIFF_L];
    "umull" M::Widen(Widen::Mul, false, false) => [V3 LOW, UMULL_ASIMDDIFF_L];
    "umull2" M::Widen(Widen::Mul, false, true) => [V3 HIGH, UMULL_ASIMDDIFF_L];
    "smlal" M::Widen(Widen::MulAdd, true, false) => [V3 LOW, SMLAL_ASIMDDIFF_L];
    "smlal2" M::Widen(Widen::MulAdd, true, true) => [V3 HIGH, SMLAL_ASIMDDIFF_L];
    "umlal" M::Widen(Widen::MulAdd, false, false) => [V3 LOW, UMLAL_ASIMDDIFF_L];
    "umlal2" M::Widen(Widen::MulAdd, false, true) => [V3 HIGH, UMLAL_ASIMDDIFF_L];
    "smlsl" M::Widen(Widen::MulSub, true, false) => [V3 LOW, SMLSL_ASIMDDIFF_L];
    "smlsl2" M::Widen(Widen::MulSub, true, true) => [V3 HIGH, SMLSL_ASIMDDIFF_L];
    "umlsl" M::Widen(Widen::MulSub, false, false) => [V3 LOW, UMLSL_ASIMDDIFF_L];
    "umlsl2" M::Widen(Widen::MulSub, false, true) => [V3 HIGH, UMLSL_ASIMDDIFF_L];
    "pmull" M::Widen(Widen::Poly, false, false) => [
        V3 Sizes::of(&[V8B, V1D]), PMULL_ASIMDDIFF_L
    ];
    "pmull2" M::Widen(Widen::Poly, false, true) => [
        V3 Sizes::of(&[V16B, V2D]), PMULL_ASIMDDIFF_L
    ];
    "aese" M::Aes(0) => [V2 Sizes::of(&[V16B]), AESE_B_CRYPTOAES];
    "aesd" M::Aes(1) => [V2 Sizes::of(&[V16B]), AESD_B_CRYPTOAES];
    "aesmc" M::Aes(2) => [V2 Sizes::of(&[V16B]), AESMC_B_CRYPTOAES];
    "aesimc" M::Aes(3) => [V2 Sizes::of(&[V16B]), AESIMC_B_CRYPTOAES];
    "sha1c" M::Sha1(0) => [V3 Sizes::of(&[V4S]), SHA1C_QSV_CRYPTOSHA3];
    "sha1p" M::Sha1(1) => [V3 Sizes::of(&[V4S]), SHA1P_QSV_CRYPTOSHA3];
    "sha1m" M::Sha1(2) => [V3 Sizes::of(&[V4S]), SHA1M_QSV_CRYPTOSHA3];
    "sha1h" M::Sha1(3) => [V2 Sizes::of(&[V4S]), SHA1H_SS_CRYPTOSHA2];
    "sha1su0" M::Sha1(4) => [V3 Sizes::of(&[V4S]), SHA1SU0_VVV_CRYPTOSHA3];
    "sha1su1" M::Sha1(5) => [V2 Sizes::of(&[V4S]), SHA1SU1_VV_CRYPTOSHA2];
    "sha256h" M::Sha256(0) => [V3 Sizes::of(&[V4S]), SHA256H_QQV_CRYPTOSHA3];
    "sha256h2" M::Sha256(1) => [V3 Sizes::of(&[V4S]), SHA256H2_QQV_CRYPTOSHA3];
    "sha256su0" M::Sha256(2) => [V2 Sizes::of(&[V4S]), SHA256SU0_VV_CRYPTOSHA2];
    "sha256su1" M::Sha256(3) => [V3 Sizes::of(&[V4S]), SHA256SU1_VVV_CRYPTOSHA3];
    "sha512h" M::Sha512(0) => [V3 Sizes::of(&[V2D]), SHA512H_QQV_CRYPTOSHA512_3];
    "sha512h2" M::Sha512(1) => [V3 Sizes::of(&[V2D]), SHA512H2_QQV_CRYPTOSHA512_3];
    "sha512su0" M::Sha512(2) => [V2 Sizes::of(&[V2D]), SHA512SU0_VV2_CRYPTOSHA512_2];
    "sha512su1" M::Sha512(3) => [V3 Sizes::of(&[V2D]), SHA512SU1_VVV2_CRYPTOSHA512_3];
    "rax1" M::Rax1 => [V3 Sizes::of(&[V2D]), RAX1_VVV2_CRYPTOSHA512_3];
    "eor3" M::Eor3 => [V4 Sizes::of(&[V16B]), EOR3_VVV16_CRYPTO4];
    "bcax" M::Bcax => [V4 Sizes::of(&[V16B]), BCAX_VVV16_CRYPTO4];
    "xar" M::Xar => [Xar Sizes::of(&[V2D]), XAR_VVV2_CRYPTO3_IMM6];
];
