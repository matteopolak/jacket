//! What editors show for each name `#asm ARM64` takes: operand forms, the feature it needs and
//! one sentence on what it does.
use super::{Layout, Sem, Size, VOp, Widen, instructions, is_alias, named};

/// One name, described.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Described {
    pub name: &'static str,
    /// Operand forms, such as `add.T d: vec, n: vec, m: vec`; `.T` stands for an arrangement.
    pub forms: Vec<String>,
    /// The `FEAT_` name hardware needs, without the prefix, or `ARM64`.
    pub feature: &'static str,
    pub description: String,
}

/// Table rows written under another name.
const HIDDEN: [&str; 2] = ["ldpv", "stpv"];

/// The names that are only another way to write an instruction, with their forms and meaning.
const ALIASES: &[(&str, &str, &str)] = &[
    ("asr", "d, n, imm/m", "Shift right, keeping the sign."),
    (
        "bfi",
        "d, n, lsb, width",
        "Insert the low bits of `n` into `d` at bit `lsb`.",
    ),
    (
        "bfxil",
        "d, n, lsb, width",
        "Copy bits of `n` from `lsb` into the low bits of `d`.",
    ),
    (
        "cinc",
        "d, n, cond",
        "`n` plus one if the condition holds, else `n`.",
    ),
    (
        "cinv",
        "d, n, cond",
        "`n` inverted if the condition holds, else `n`.",
    ),
    ("cmn", "n, m", "Set the flags from `n + m`."),
    ("cmp", "n, m", "Set the flags from `n - m`."),
    (
        "cneg",
        "d, n, cond",
        "`n` negated if the condition holds, else `n`.",
    ),
    ("cset", "d, cond", "1 if the condition holds, else 0."),
    (
        "csetm",
        "d, cond",
        "All ones if the condition holds, else 0.",
    ),
    ("lsl", "d, n, imm/m", "Shift left."),
    ("lsr", "d, n, imm/m", "Shift right, filling with zeros."),
    ("mneg", "d, n, m", "`-(n * m)`."),
    (
        "mov",
        "d, n/imm",
        "Copy a register, or load a constant one instruction can make.",
    ),
    ("mul", "d, n, m", "`n * m`."),
    ("mvn", "d, n", "Invert every bit."),
    ("neg", "d, n", "`-n`."),
    ("negs", "d, n", "`-n`, setting the flags."),
    ("ngc", "d, n", "`-n` minus the borrow."),
    ("ngcs", "d, n", "`-n` minus the borrow, setting the flags."),
    ("ror", "d, n, imm/m", "Rotate right."),
    (
        "sbfiz",
        "d, n, lsb, width",
        "Sign-extend the low bits of `n` and shift them to `lsb`.",
    ),
    (
        "sbfx",
        "d, n, lsb, width",
        "Extract bits from `lsb`, sign-extended.",
    ),
    ("smull", "d, n, m", "Signed 32 by 32 multiply into 64 bits."),
    ("sxtb", "d, n", "Sign-extend the low byte."),
    ("sxth", "d, n", "Sign-extend the low 16 bits."),
    ("sxtl", "d, n", "Widen the low half of the lanes, signed."),
    ("sxtl2", "d, n", "Widen the high half of the lanes, signed."),
    ("sxtw", "d, n", "Sign-extend the low 32 bits."),
    ("tst", "n, m", "Set the flags from `n & m`."),
    (
        "ubfiz",
        "d, n, lsb, width",
        "Shift the low bits of `n` to `lsb`, zeros elsewhere.",
    ),
    ("ubfx", "d, n, lsb, width", "Extract bits from `lsb`."),
    (
        "umull",
        "d, n, m",
        "Unsigned 32 by 32 multiply into 64 bits.",
    ),
    ("uxtb", "d, n", "Zero-extend the low byte."),
    ("uxth", "d, n", "Zero-extend the low 16 bits."),
    ("uxtl", "d, n", "Widen the low half of the lanes, unsigned."),
    (
        "uxtl2",
        "d, n",
        "Widen the high half of the lanes, unsigned.",
    ),
];

/// The operands a layout takes, and whether they are vectors.
fn operands(layout: Layout) -> &'static str {
    match layout {
        Layout::R1 => "d",
        Layout::R2 | Layout::V2 | Layout::Across => "d, n",
        Layout::R3 | Layout::V3 => "d, n, m",
        Layout::R4 | Layout::V4 => "d, n, m, a",
        Layout::Shifted => "d, n, m [, lsl/lsr/asr/ror amount]",
        Layout::Imm12 | Layout::LogicImm => "d, n, imm",
        Layout::MoveWide => "d, imm16 [, lsl amount]",
        Layout::Bitfield => "d, n, immr, imms",
        Layout::Extr => "d, n, m, lsb",
        Layout::CondCmpReg | Layout::CondCmpImm => "n, m/imm, nzcv, cond",
        Layout::CondSel => "d, n, m, cond",
        Layout::None => "",
        Layout::Barrier => "option",
        Layout::MemScaled | Layout::MemUnscaled => "t, [n + imm]",
        Layout::MemRegister => "t, [n + m*size]",
        Layout::Pair => "t, t2, [n + imm]",
        Layout::MemBase => "t, [n]",
        Layout::Atomic => "s, t, [n]",
        Layout::Prefetch => "op, [n + imm]",
        Layout::ShiftRight | Layout::ShiftLeft => "d, n, shift",
        Layout::Ext => "d, n, m, byte",
        Layout::Table1 => "d, table, indices",
        Layout::Table2 => "d, table, table2, indices",
        Layout::Table3 => "d, table, table2, table3, indices",
        Layout::Table4 => "d, table, table2, table3, table4, indices",
        Layout::DupElement => "d, n, index",
        Layout::DupGpr => "d, n: gpr",
        Layout::InsertGpr => "d, index, n: gpr",
        Layout::InsertElement => "d, index, n, index",
        Layout::MoveElement => "d: gpr, n, index",
        Layout::MoveImm => "d, imm8 [, lsl amount]",
        Layout::Xar => "d, n, m, rotation",
    }
}

fn vector_op(op: VOp) -> &'static str {
    use VOp as V;

    match op {
        V::Add => "Add each lane.",
        V::Sub => "Subtract each lane.",
        V::Mul => "Multiply each lane.",
        V::Mla => "Multiply each lane and add to the destination.",
        V::Mls => "Multiply each lane and subtract from the destination.",
        V::CmEq => "Set each lane to all ones where the lanes are equal.",
        V::CmGt => "Set each lane to all ones where `n` is greater, signed.",
        V::CmGe => "Set each lane to all ones where `n` is greater or equal, signed.",
        V::CmLe => "Set each lane to all ones where `n` is at most zero.",
        V::CmLt => "Set each lane to all ones where `n` is below zero.",
        V::CmHi => "Set each lane to all ones where `n` is greater, unsigned.",
        V::CmHs => "Set each lane to all ones where `n` is greater or equal, unsigned.",
        V::CmTst => "Set each lane to all ones where `n & m` is not zero.",
        V::SMax => "Larger of each pair of lanes, signed.",
        V::SMin => "Smaller of each pair of lanes, signed.",
        V::UMax => "Larger of each pair of lanes, unsigned.",
        V::UMin => "Smaller of each pair of lanes, unsigned.",
        V::AddP => "Add adjacent lanes of both sources.",
        V::SMaxP => "Larger of adjacent lanes, signed.",
        V::SMinP => "Smaller of adjacent lanes, signed.",
        V::UMaxP => "Larger of adjacent lanes, unsigned.",
        V::UMinP => "Smaller of adjacent lanes, unsigned.",
        V::SqAdd => "Add each lane, saturating, signed.",
        V::UqAdd => "Add each lane, saturating, unsigned.",
        V::SqSub => "Subtract each lane, saturating, signed.",
        V::UqSub => "Subtract each lane, saturating, unsigned.",
        V::SShl => "Shift each lane by a signed amount, keeping the sign.",
        V::UShl => "Shift each lane by a signed amount.",
        V::SRShl => "Shift each lane by a signed amount, rounding, signed.",
        V::URShl => "Shift each lane by a signed amount, rounding, unsigned.",
        V::SAbd => "Absolute difference of each lane, signed.",
        V::UAbd => "Absolute difference of each lane, unsigned.",
        V::SHAdd => "Halved sum of each lane, signed.",
        V::UHAdd => "Halved sum of each lane, unsigned.",
        V::SRHAdd => "Rounded halved sum of each lane, signed.",
        V::URHAdd => "Rounded halved sum of each lane, unsigned.",
        V::And => "`n & m`.",
        V::Bic => "`n & ~m`.",
        V::Orr => "`n | m`.",
        V::Orn => "`n | ~m`.",
        V::Eor => "`n ^ m`.",
        V::Bsl => "Each bit from `n` where the destination has a one, else from `m`.",
        V::Bit => "Insert each bit of `n` where `m` has a one.",
        V::Bif => "Insert each bit of `n` where `m` has a zero.",
        V::FAdd => "Add each float lane.",
        V::FSub => "Subtract each float lane.",
        V::FMul => "Multiply each float lane.",
        V::FDiv => "Divide each float lane.",
        V::FMla => "Multiply each float lane and add to the destination, rounding once.",
        V::FMls => "Multiply each float lane and subtract from the destination, rounding once.",
        V::FMax => "Larger of each pair of float lanes.",
        V::FMin => "Smaller of each pair of float lanes.",
        V::FMaxNm => "Larger of each pair of float lanes, a number over a quiet NaN.",
        V::FMinNm => "Smaller of each pair of float lanes, a number over a quiet NaN.",
        V::FCmEq => "Set each lane to all ones where the floats are equal.",
        V::FCmGe => "Set each lane to all ones where `n` is greater or equal.",
        V::FCmGt => "Set each lane to all ones where `n` is greater.",
        V::FAbd => "Absolute difference of each float lane.",
        V::FAddP => "Add adjacent float lanes.",
        V::FMaxP => "Larger of adjacent float lanes.",
        V::FMinP => "Smaller of adjacent float lanes.",
        V::FMaxNmP => "Larger of adjacent float lanes, a number over a quiet NaN.",
        V::FMinNmP => "Smaller of adjacent float lanes, a number over a quiet NaN.",
        V::Rev16 => "Reverse the bytes within each 16 bits.",
        V::Rev32 => "Reverse the elements within each 32 bits.",
        V::Rev64 => "Reverse the elements within each 64 bits.",
        V::Cls => "Count the leading sign bits of each lane.",
        V::Clz => "Count the leading zeros of each lane.",
        V::Cnt => "Count the one bits of each byte.",
        V::Abs => "Absolute value of each lane.",
        V::Neg => "Negate each lane.",
        V::SqAbs => "Absolute value of each lane, saturating.",
        V::SqNeg => "Negate each lane, saturating.",
        V::Not => "Invert every bit.",
        V::Rbit => "Reverse the bits of each byte.",
        V::Xtn(_) => "Narrow each lane to its low half.",
        V::SqXtn(_) => "Narrow each lane, saturating, signed.",
        V::UqXtn(_) => "Narrow each lane, saturating, unsigned.",
        V::SqXtun(_) => "Narrow each signed lane to an unsigned one, saturating.",
        V::FAbs => "Absolute value of each float lane.",
        V::FNeg => "Negate each float lane.",
        V::FSqrt => "Square root of each float lane.",
        V::FRintN => "Round each float lane to the nearest integer, ties to even.",
        V::FRintM => "Round each float lane down.",
        V::FRintP => "Round each float lane up.",
        V::FRintZ => "Round each float lane toward zero.",
        V::FRintA => "Round each float lane to the nearest integer, ties away from zero.",
        V::ScvtF => "Convert each signed integer lane to a float.",
        V::UcvtF => "Convert each unsigned integer lane to a float.",
        V::FcvtZs => "Convert each float lane to a signed integer, toward zero.",
        V::FcvtZu => "Convert each float lane to an unsigned integer, toward zero.",
        V::SShr => "Shift each lane right by a constant, keeping the sign.",
        V::UShr => "Shift each lane right by a constant.",
        V::SSra => "Shift right keeping the sign, then add to the destination.",
        V::USra => "Shift right, then add to the destination.",
        V::Shl => "Shift each lane left by a constant.",
        V::Sri => "Shift right and insert into the destination.",
        V::Sli => "Shift left and insert into the destination.",
        V::Shrn(_) => "Shift right and narrow each lane.",
        V::Shll(..) => "Widen each lane and shift it left.",
        V::Uzp(_) => "Take every other lane of both sources.",
        V::Trn(_) => "Interleave the even or odd lanes of both sources.",
        V::Zip(_) => "Interleave half the lanes of each source.",
        V::Ext => "Take 16 bytes starting inside `n` and running into `m`.",
        V::Tbl => "Look up each byte in a table of registers; 0 past its end.",
        V::Tbx => "Look up each byte in a table of registers; unchanged past its end.",
        V::Dup => "Copy one value to every lane.",
        V::Ins => "Replace one lane.",
        V::SMov => "Move a lane to a general register, sign-extended.",
        V::UMov => "Move a lane to a general register.",
        V::MovI => "Set every lane to a constant.",
        V::MvnI => "Set every lane to an inverted constant.",
        V::AddV => "Add all the lanes.",
        V::SAddLv => "Add all the lanes into a wider result, signed.",
        V::UAddLv => "Add all the lanes into a wider result, unsigned.",
        V::SMaxV => "Largest lane, signed.",
        V::SMinV => "Smallest lane, signed.",
        V::UMaxV => "Largest lane, unsigned.",
        V::UMinV => "Smallest lane, unsigned.",
    }
}

fn sentence(sem: Sem) -> &'static str {
    match sem {
        Sem::AddSub(false, false) => "`n + m`.",
        Sem::AddSub(true, false) => "`n - m`.",
        Sem::AddSub(false, true) => "`n + m`, setting the flags.",
        Sem::AddSub(true, true) => "`n - m`, setting the flags.",
        Sem::Carry(false, _) => "`n + m` plus the carry flag.",
        Sem::Carry(true, _) => "`n - m` minus the borrow.",
        Sem::Logic(0, false, _) => "`n & m`.",
        Sem::Logic(0, true, _) => "`n & ~m`.",
        Sem::Logic(1, false, _) => "`n | m`.",
        Sem::Logic(1, true, _) => "`n | ~m`.",
        Sem::Logic(_, false, _) => "`n ^ m`.",
        Sem::Logic(_, true, _) => "`n ^ ~m`.",
        Sem::MoveWide(0) => "Load an inverted 16-bit constant at a position.",
        Sem::MoveWide(2) => "Load a 16-bit constant at a position, zeros elsewhere.",
        Sem::MoveWide(_) => "Replace 16 bits with a constant, keeping the rest.",
        Sem::Bitfield(0) => "Signed bitfield move.",
        Sem::Bitfield(1) => "Bitfield insert, keeping the other bits.",
        Sem::Bitfield(_) => "Unsigned bitfield move.",
        Sem::Extr => "Take a register's width of bits from `n:m` starting at `lsb`.",
        Sem::ShiftReg(0) => "Shift left by a register.",
        Sem::ShiftReg(1) => "Shift right by a register, filling with zeros.",
        Sem::ShiftReg(2) => "Shift right by a register, keeping the sign.",
        Sem::ShiftReg(_) => "Rotate right by a register.",
        Sem::Div(false) => "Unsigned `n / m`; 0 when `m` is 0.",
        Sem::Div(true) => "Signed `n / m`; 0 when `m` is 0.",
        Sem::Crc(_, false) => "CRC-32 step over the value.",
        Sem::Crc(_, true) => "CRC-32C step over the value.",
        Sem::Rbit => "Reverse the bits.",
        Sem::Rev(_) => "Reverse the bytes within each group.",
        Sem::Clz => "Count the leading zeros.",
        Sem::Cls => "Count the leading sign bits.",
        Sem::MulAdd(false) => "`a + n * m`.",
        Sem::MulAdd(true) => "`a - n * m`.",
        Sem::MulAddLong(..) => "32 by 32 multiply, added to or taken from 64 bits.",
        Sem::MulHigh(true) => "High half of the signed 128-bit product.",
        Sem::MulHigh(false) => "High half of the unsigned 128-bit product.",
        Sem::CondCmp(_) => "Compare if the condition holds, else set the flags given.",
        Sem::CondSel(false, false) => "`n` if the condition holds, else `m`.",
        Sem::CondSel(false, true) => "`n` if the condition holds, else `m + 1`.",
        Sem::CondSel(true, false) => "`n` if the condition holds, else `~m`.",
        Sem::CondSel(true, true) => "`n` if the condition holds, else `-m`.",
        Sem::Nop => "Do nothing.",
        Sem::Barrier => "Order memory accesses or instruction fetch.",
        Sem::Load(..) => "Load from memory.",
        Sem::Store(_) => "Store to memory.",
        Sem::LoadPair(_) => "Load two values from memory.",
        Sem::StorePair => "Store two values to memory.",
        Sem::LoadAcquire(_) => "Load, ordered before later accesses.",
        Sem::StoreRelease(_) => "Store, ordered after earlier accesses.",
        Sem::Cas(_) => "Compare and swap, atomically.",
        Sem::Atomic(0, _) => "Atomically add, returning the old value.",
        Sem::Atomic(1, _) => "Atomically clear bits, returning the old value.",
        Sem::Atomic(2, _) => "Atomically exclusive-or, returning the old value.",
        Sem::Atomic(3, _) => "Atomically set bits, returning the old value.",
        Sem::Atomic(..) => "Atomically swap, returning the old value.",
        Sem::Prefetch => "Hint that the address will be used.",
        Sem::Vector(op) => vector_op(op),
        Sem::Widen(kind, signed, _) => match (kind, signed) {
            (Widen::Poly, _) => "Carry-less multiply into double-width lanes.",
            (Widen::Add | Widen::AddWide, true) => "Widening add, signed.",
            (Widen::Add | Widen::AddWide, false) => "Widening add, unsigned.",
            (Widen::Sub, true) => "Widening subtract, signed.",
            (Widen::Sub, false) => "Widening subtract, unsigned.",
            (_, true) => "Widening multiply, signed.",
            (_, false) => "Widening multiply, unsigned.",
        },
        Sem::Aes(0) => "One AES encryption round without MixColumns.",
        Sem::Aes(1) => "One AES decryption round without InvMixColumns.",
        Sem::Aes(2) => "AES MixColumns.",
        Sem::Aes(_) => "AES InvMixColumns.",
        Sem::Sha1(_) => "Part of the SHA-1 compression or message schedule.",
        Sem::Sha256(_) => "Part of the SHA-256 compression or message schedule.",
        Sem::Sha512(_) => "Part of the SHA-512 compression or message schedule.",
        Sem::Rax1 => "`n ^ rotl(m, 1)` on each 64-bit lane.",
        Sem::Eor3 => "`n ^ m ^ a`.",
        Sem::Bcax => "`n ^ (m & ~a)`.",
        Sem::Xar => "Exclusive-or, then rotate each 64-bit lane right.",
    }
}

fn alias(name: &str) -> Option<Described> {
    let &(name, operands, description) = ALIASES.iter().find(|a| a.0 == name)?;

    Some(Described {
        name,
        forms: vec![format!("{name} {operands}")],
        feature: "ARM64",
        description: description.to_owned(),
    })
}

fn row(name: &str) -> Option<Described> {
    let instruction = named(name)?;
    let mut forms: Vec<String> = Vec::new();

    // `ldp` and `stp` of vector registers are rows of their own.
    let pair = match name {
        "ldp" => named("ldpv"),
        "stp" => named("stpv"),
        _ => None,
    };

    for encoding in instruction
        .encodings
        .iter()
        .chain(pair.iter().flat_map(|p| p.encodings))
    {
        let arranged = encoding.sizes.iter().any(Size::is_arrangement);
        let suffix = if arranged {
            ".T"
        } else {
            ""
        };
        let form = format!("{name}{suffix} {}", operands(encoding.layout));
        let form = form.trim_end().to_owned();

        if !forms.contains(&form) {
            forms.push(form);
        }
    }

    let first = instruction.encodings.first()?;
    let feature = match first.code.features.split_whitespace().next() {
        Some("FP") | None => "ARM64",
        Some(feature) => feature,
    };

    Some(Described {
        name: instruction.name,
        forms,
        feature,
        description: sentence(instruction.sem).to_owned(),
    })
}

/// The entry for `name`, a size suffix already stripped.
#[must_use]
pub fn describe(name: &str) -> Option<Described> {
    if HIDDEN.contains(&name) {
        return None;
    }

    row(name).or_else(|| alias(name))
}

/// Every name, sorted.
#[must_use]
pub fn described() -> Vec<Described> {
    let mut all: Vec<Described> = instructions()
        .iter()
        .filter(|i| !HIDDEN.contains(&i.name))
        .filter_map(|i| row(i.name))
        .collect();

    all.extend(
        ALIASES
            .iter()
            .filter(|a| is_alias(a.0) && named(a.0).is_none())
            .filter_map(|a| alias(a.0)),
    );
    all.sort_by_key(|d| d.name);
    all
}

#[cfg(test)]
mod tests {
    use super::super::is_mnemonic;
    use super::*;

    #[test]
    fn every_name_the_block_takes_is_described() {
        let all = described();

        for d in &all {
            assert!(is_mnemonic(d.name), "{}", d.name);
            assert!(
                d.forms.iter().all(|f| f.starts_with(d.name)),
                "{:?}",
                d.forms
            );
        }

        for i in instructions() {
            assert!(
                HIDDEN.contains(&i.name) || describe(i.name).is_some(),
                "{}",
                i.name
            );
        }

        for name in super::super::alias::ALIASES {
            assert!(describe(name).is_some(), "{name}");
        }

        assert_eq!(describe("aese").unwrap().feature, "AES");
        assert_eq!(describe("add").unwrap().feature, "ARM64");
    }
}
