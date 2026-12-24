//! `#asm` blocks against the target: a block that goes into the program must be for its CPU.
use std::sync::Arc;

use super::{Compiler, Result, err_help};
use crate::diagnostics::Code;
use crate::source::Span;
use crate::target::TargetCpu;

impl Compiler {
    /// The `#asm` blocks of the program that are written for a CPU other than the target's,
    /// which a build for the target cannot hold. With `checked`, those of the declarations
    /// nothing uses too, as a library's are.
    pub fn off_target_asm(&self, checked: bool) -> Vec<super::OffTargetAsm> {
        let cpu = self.options.cpu();

        self.out
            .asm_blocks_in_program(checked)
            .into_iter()
            .filter(|block| {
                cpu != if block.source.arm {
                    TargetCpu::Arm64
                } else {
                    TargetCpu::X64
                }
            })
            .map(|block| super::OffTargetAsm {
                span: self
                    .pr
                    .asm_spans
                    .get(&(Arc::as_ptr(&block) as usize))
                    .copied()
                    .unwrap_or(Span::NONE),
                arm: block.source.arm,
            })
            .collect()
    }

    /// An `#asm` block that goes into the program must be the target's. One that only compile
    /// time runs is computed by the interpreter, on any machine.
    pub(super) fn check_asm_target(&self) -> Result<()> {
        let Some(found) = self.off_target_asm(false).into_iter().next() else {
            return Ok(());
        };
        let (written, guard) = if found.arm {
            ("arm64", ".ARM64")
        } else {
            ("x86-64", ".X64")
        };

        err_help(
            Code::AsmTargetMismatch,
            found.span,
            format!(
                "this `#asm` block is {written} and the program is built for {}",
                crate::target::target_name(self.options.os, self.options.cpu)
            ),
            format!("put it in `#if CPU == {guard}`, with a plain path in the `else`"),
        )
    }
}
