//! What a block's variables need on the way in: which registers can stay unloaded, and which
//! inputs stay in memory.
use super::{Bank, Builder, GPR_ORDER, Line, Source};
use crate::x64::{Op, Sem, VOp};

impl Builder<'_> {
    /// Whether the first line that names variable `v` overwrites all of it without reading it.
    pub(super) fn overwrites_first(&self, v: usize, lines: &[Line<'_>]) -> bool {
        let names = |operand: &Source| match *operand {
            Source::Var(at) => at == v,
            Source::Mem(m) => m.base == Some(v) || m.index.is_some_and(|(at, _)| at == v),
            Source::Imm(_) => false,
        };
        let Some(line) = lines.iter().find(|line| {
            line.operands.iter().any(names) || line.mask.is_some_and(|(at, _)| at == v)
        }) else {
            return false;
        };

        if line.mask.is_some() || line.operands.first() != Some(&Source::Var(v)) {
            return false;
        }

        // A narrow write of a general-purpose register keeps the rest of it; a 32-bit one
        // clears the upper half.
        let variable = &self.variables[v];
        let whole = variable.bank != Bank::Gpr
            || self
                .size(line)
                .is_ok_and(|size| size >= 4 || size >= variable.bytes);
        let zeroes = matches!(
            line.instruction.name.as_str(),
            "xor"
                | "sub"
                | "pxor"
                | "xorps"
                | "xorpd"
                | "vpxor"
                | "vpxord"
                | "vpxorq"
                | "vxorps"
                | "vxorpd"
        ) && line.operands.iter().all(|o| *o == Source::Var(v));
        let moves = matches!(
            line.instruction.sem(),
            Sem::Core(Op::Mov | Op::Lea) | Sem::Vector(VOp::Move | VOp::MovScalarInt(_))
        ) && !line.operands.iter().skip(1).any(names);

        whole && (zeroes || moves)
    }

    /// The general-purpose inputs to leave in the context when there are more variables than
    /// registers: 64-bit values the block only ever copies out with `mov`.
    pub(super) fn spills(&self, lines: &[Line<'_>], wanted: &[Option<u8>]) -> Vec<usize> {
        let general = self
            .variables
            .iter()
            .filter(|v| v.bank == Bank::Gpr)
            .count();
        // One more register holds the context's address.
        let excess = (general + 1).saturating_sub(GPR_ORDER.len());

        if general <= GPR_ORDER.len() {
            return Vec::new();
        }

        let only_copied = |v: usize| {
            lines.iter().all(|line| {
                let copy = matches!(line.instruction.sem(), Sem::Core(Op::Mov));
                let elsewhere = line.operands.iter().enumerate().any(|(i, o)| match *o {
                    Source::Var(at) => at == v && !(copy && i == 1),
                    Source::Mem(m) => m.base == Some(v) || m.index.is_some_and(|(at, _)| at == v),
                    Source::Imm(_) => false,
                });

                !elsewhere && line.mask.is_none_or(|(at, _)| at != v)
            })
        };

        (0..self.variables.len())
            .filter(|&v| {
                let variable = &self.variables[v];

                variable.bank == Bank::Gpr
                    && variable.bytes == 8
                    && wanted[v].is_none()
                    && only_copied(v)
            })
            .take(excess)
            .collect()
    }
}
