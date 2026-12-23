//! The `#asm` blocks this backend takes: those made only of the instructions it has a helper
//! for, which are the two the standard library asks the processor about itself with. Any other
//! block sends the build to LLVM.
//!
//! The helpers run one instruction at a time, so each line loads its inputs from the variables
//! and stores its results, which is what the whole block does when nothing else is in it.
use cranelift_codegen::ir::{InstBuilder, MemFlagsData, Value, types};
use jaic::ir::asm::{AsmInst, AsmLine, Source};

use super::R;
use super::data::Helper;
use super::function::Cx;

/// A line a helper runs: its helper, the variables it reads and those it writes. Both are in the
/// order of the helper's arguments and results.
struct Step {
    helper: Helper,
    reads: Vec<usize>,
    writes: Vec<usize>,
}

fn step(line: &AsmLine) -> Option<Step> {
    if line.suffix.is_some() || line.dynamic.is_some() {
        return None;
    }

    let variables: Vec<usize> = line
        .operands
        .iter()
        .map(|operand| match operand {
            Source::Var(v) => Some(*v),
            _ => None,
        })
        .collect::<Option<_>>()?;

    match (line.name.as_str(), &variables[..]) {
        // eax (the leaf), ebx, ecx (the subleaf), edx.
        ("cpuid", &[a, b, c, d]) => Some(Step {
            helper: Helper::CpuId,
            reads: vec![a, c],
            writes: vec![a, b, c, d],
        }),
        // edx, eax, ecx (the register asked about).
        ("xgetbv", &[high, low, index]) => Some(Step {
            helper: Helper::Xgetbv,
            reads: vec![index],
            writes: vec![high, low],
        }),
        _ => None,
    }
}

/// The helpers the block's lines call.
pub(crate) fn helpers(asm: &AsmInst) -> impl Iterator<Item = Helper> {
    asm.block
        .source
        .lines
        .iter()
        .filter_map(|line| step(line).map(|step| step.helper))
}

/// Whether every line of the block has a helper.
pub(crate) fn takes(asm: &AsmInst) -> bool {
    asm.block
        .source
        .lines
        .iter()
        .all(|line| step(line).is_some())
}

impl Cx<'_, '_> {
    pub(crate) fn asm_block(&mut self, asm: &AsmInst) -> R<()> {
        let source = &asm.block.source;

        for line in &source.lines {
            let step = step(line).ok_or("an `#asm` block with an instruction of its own")?;
            let mut call: Vec<Value> = Vec::with_capacity(step.reads.len() + 1);
            let flags = MemFlagsData::new();

            for &v in &step.reads {
                let address = self.get(asm.args[v])?;

                // Both instructions take 32 bits, the low ones of a wider variable.
                call.push(self.b.ins().load(types::I32, flags, address, 0));
            }

            let out = self.call_temp(16, 4);

            call.push(out);
            self.call_helper(step.helper, &call);

            for (at, &v) in step.writes.iter().enumerate() {
                let mut value = self.b.ins().load(types::I32, flags, out, 4 * at as i32);

                // Writing a 32-bit register clears the rest of the 64-bit one.
                if source.variables[v].bytes == 8 {
                    value = self.b.ins().uextend(types::I64, value);
                }

                let address = self.get(asm.args[v])?;

                self.b.ins().store(flags, value, address, 0);
            }
        }

        Ok(())
    }
}
