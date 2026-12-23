//! `#asm ARM64` blocks: Arm's names, destination first. The operands become the same variables
//! an x86 block has; the plan and the encodings are `jaic_asm::a64::block`.
use jaic_isa::a64::{Layout, is_alias, is_mnemonic, named};
use jaic_isa::x64::block::{Bank, Source};

use super::{Lowering, Operanded};
use crate::ast::{AsmDecl, AsmInst, AsmOperand, AsmSize, ExprKind as E};
use crate::diagnostics::Code;
use crate::ir::asm::AsmLine;
use crate::sema::lower::FnCtx;
use crate::sema::{Compiler, Result, ScopeId, err, err_help};

/// The feature names a block may write after `ARM64`.
pub(super) const FEATURES: &[&str] = &[
    "NEON", "CRC32", "AES", "PMULL", "SHA1", "SHA256", "SHA512", "SHA3", "LSE",
];

/// The number of a barrier's or prefetch's option, written as Arm names it (`dmb ish`,
/// `prfm pldl1keep, [p]`).
fn named_option(instruction: &str, option: &str) -> Option<i64> {
    match instruction {
        "dmb" | "dsb" | "isb" => Some(match option {
            "oshld" => 1,
            "oshst" => 2,
            "osh" => 3,
            "nshld" => 5,
            "nshst" => 6,
            "nsh" => 7,
            "ishld" => 9,
            "ishst" => 10,
            "ish" => 11,
            "ld" => 13,
            "st" => 14,
            "sy" => 15,
            _ => return None,
        }),
        // The kind, then the cache level, then whether to keep the line.
        "prfm" => {
            let (kind, rest) = option.split_at_checked(3)?;
            let (level, policy) = rest.split_at_checked(2)?;
            let kind = ["pld", "pli", "pst"].iter().position(|&k| k == kind)?;
            let level = ["l1", "l2", "l3"].iter().position(|&l| l == level)?;
            let policy = ["keep", "strm"].iter().position(|&p| p == policy)?;

            i64::try_from(kind * 8 + level * 2 + policy).ok()
        }
        _ => None,
    }
}

/// The names that take a condition as their last operand.
const CONDITIONAL: &[&str] = &[
    "csel", "csinc", "csinv", "csneg", "cset", "csetm", "cinc", "cinv", "cneg", "ccmp", "ccmn",
];

/// A condition's number.
fn condition(name: &str) -> Option<u8> {
    let names = [
        "eq", "ne", "cs", "cc", "mi", "pl", "vs", "vc", "hi", "ls", "ge", "lt", "gt", "le", "al",
    ];
    let name = match name {
        "hs" => "cs",
        "lo" => "cc",
        other => other,
    };

    names
        .iter()
        .position(|&n| n == name)
        .and_then(|at| u8::try_from(at).ok())
}

/// Whether the operand at `position` of a vector instruction is a general register.
fn general_position(layout: Layout, position: usize) -> bool {
    match layout {
        Layout::DupGpr => position == 1,
        Layout::InsertGpr => position == 2,
        Layout::MoveElement => position == 0,
        _ => false,
    }
}

impl Compiler {
    pub(super) fn asm_arm_line(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        lowering: &mut Lowering,
        inst: &AsmInst,
    ) -> Result<AsmLine> {
        let name = inst.mnemonic.name.as_str();

        if !is_mnemonic(name) {
            let span = inst.mnemonic.span;

            return if jaic_isa::x64::named(name).is_some() {
                err(
                    Code::AsmUnsupported,
                    span,
                    format!("`{name}` is an x86 instruction, and this block is `#asm ARM64`"),
                )
            } else {
                err(
                    Code::AsmUnsupported,
                    span,
                    format!("unsupported arm64 #asm instruction `{name}`"),
                )
            };
        }

        let suffix = match &inst.size {
            None => None,
            Some(AsmSize::Suffix(s)) => Some(s.name.as_str().to_owned()),
            Some(AsmSize::Dynamic(e)) => {
                return err_help(
                    Code::AsmSizeSuffix,
                    e.span,
                    "an arm64 instruction takes no `?` size",
                    "write `.w`, `.x` or an arrangement such as `.4s`",
                );
            }
        };

        if inst.evex.mask.is_some() || inst.evex.round.is_some() {
            return err(
                Code::AsmUnsupported,
                inst.span,
                "masks and rounding modes are x86 (EVEX) operands",
            );
        }

        // A size that names vector registers, or a name that only has such sizes.
        let layout = named(name).map(|i| i.encodings[0].layout);
        let vector = match suffix.as_deref() {
            Some("w" | "x") => false,
            Some(_) => true,
            None => named(name).filter(|_| !is_alias(name)).is_some_and(|i| {
                i.encodings.iter().all(|e| {
                    !e.sizes.has(jaic_isa::a64::Size::W) && !e.sizes.has(jaic_isa::a64::Size::X)
                })
            }),
        };
        // A load or store moves whichever kind of register its variable is.
        let either = matches!(name, "ldr" | "str" | "ldp" | "stp" | "ldur" | "stur");
        let bytes = match suffix.as_deref() {
            Some("8b" | "4h" | "2s" | "1d") => 8,
            _ => 16,
        };
        let mut operands = Vec::with_capacity(inst.operands.len());
        let (mut condition_at_end, mut shift) = (None, None);

        for (position, operand) in inst.operands.iter().enumerate() {
            let last = position + 1 == inst.operands.len();
            let wants_vector =
                vector && !layout.is_some_and(|l| general_position(l, position)) || either;

            let operanded = match operand {
                AsmOperand::Shift(kind, by) if last => {
                    let kinds = ["lsl", "lsr", "asr", "ror"];
                    let kind = kinds.iter().position(|&k| k == kind.name.as_str());
                    let by_value = self.asm_value(f, scope, lowering, by, false, 0)?;

                    let (Some(kind), Operanded::Source(Source::Imm(amount))) = (kind, by_value)
                    else {
                        return err(
                            Code::AsmImmediate,
                            by.span,
                            "a shift amount must be a constant",
                        );
                    };

                    shift = Some((
                        u8::try_from(kind).unwrap_or(0),
                        u8::try_from(amount).unwrap_or(u8::MAX),
                    ));

                    continue;
                }
                AsmOperand::Shift(_, by) => {
                    return err(Code::AsmOperandForm, by.span, "a shift is written last");
                }
                AsmOperand::Value(e) => {
                    if position == 0
                        && let E::Ident(id) = &e.kind
                        && let Some(option) = named_option(name, id.as_str())
                    {
                        Operanded::Source(Source::Imm(option))
                    } else {
                        if last
                            && CONDITIONAL.contains(&name)
                            && let E::Ident(id) = &e.kind
                            && let Some(code) = condition(id.as_str())
                        {
                            condition_at_end = Some(code);
                            continue;
                        }

                        lowering.register_bytes = wants_vector.then_some(bytes);

                        let value = self.asm_value(f, scope, lowering, e, wants_vector, 0)?;

                        lowering.register_bytes = None;
                        value
                    }
                }
                AsmOperand::Decl(d) => {
                    let bank = if vector && !layout.is_some_and(|l| general_position(l, position)) {
                        Bank::Vec
                    } else {
                        Bank::Gpr
                    };

                    Operanded::Source(Source::Var(
                        self.asm_arm_register(f, scope, lowering, d, bank)?,
                    ))
                }
                AsmOperand::Mem(m) => {
                    Operanded::Source(Source::Mem(self.asm_memory(f, scope, lowering, m, false)?))
                }
            };

            operands.push(match operanded {
                Operanded::Source(source) => source,
                Operanded::Float(_) => {
                    return err(
                        Code::AsmImmediate,
                        inst.span,
                        "an arm64 instruction takes no float constant: load it from a variable",
                    );
                }
            });
        }

        Ok(AsmLine {
            name: name.to_owned(),
            written: name.to_owned(),
            suffix,
            dynamic: None,
            operands,
            mask: None,
            round: None,
            condition: condition_at_end,
            shift,
        })
    }

    /// The variable of a register declared where it is used: the class written, or else the
    /// one its position takes.
    fn asm_arm_register(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        lowering: &mut Lowering,
        decl: &AsmDecl,
        bank: Bank,
    ) -> Result<usize> {
        if let Some(class) = decl.class
            && matches!(class.name.as_str(), "str" | "omr" | "kmask")
        {
            return err(
                Code::AsmOperandForm,
                class.span,
                "arm64 has `gpr` and `vec` registers",
            );
        }

        self.asm_register(f, scope, lowering, decl, bank)
    }
}
