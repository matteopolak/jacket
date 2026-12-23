//! `#asm` blocks (`Inst::Asm`) and the x86 SHA instructions of `Extensions/SIMD`, as inline
//! assembly.
//!
//! A block's instructions are already registers and bytes (`jaic_isa::x64::block`), so the
//! assembly is those bytes and the constraints say which variable is in which register. Bytes
//! need no target feature, so the rest of the procedure (and, for an `#expand` macro, of its
//! caller) stays code for the build's CPU, which the program may guard with its own `cpuid`
//! check.

use inkwell::InlineAsmDialect;
use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::types::{BasicMetadataTypeEnum, BasicType, BasicTypeEnum, IntType};
use inkwell::values::{BasicMetadataValueEnum, BasicValue, BasicValueEnum, PointerValue};
use jaic::ir::asm::{AsmInst, Built};
use jaic::ir::{Val, X86Sha};
use jaic_asm::a64::block as a64;
use jaic_isa::x64::block::{Bank, Block, Slot};

use super::inst::basic;
use super::state::FnState;
use super::{Backend, R};

/// What an inline-assembly instruction does besides computing its results.
#[derive(Clone, Copy, Default)]
struct Effects {
    /// Reads or writes memory through an address.
    memory: bool,
    /// Must run even if its results are unused.
    always: bool,
}

const GPR: [&str; 16] = [
    "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12", "r13",
    "r14", "r15",
];

impl<'ctx> Backend<'ctx, '_> {
    pub(super) fn asm_block(&self, st: &FnState<'ctx>, asm: &AsmInst) -> R<()> {
        let built = match &asm.block.built {
            Built::X64(built) if self.arch.is_x86_64() => built,
            Built::X64(_) => return Err("an x86 `#asm` block requires an x86-64 target".into()),
            Built::A64(built) => return self.arm64_block(st, asm, built),
        };
        let has_avx = st.target.has(crate::simd::Feature::Avx);

        if built.body.is_empty() {
            return Ok(());
        }

        let mut outputs: Vec<BasicTypeEnum<'ctx>> = Vec::new();
        let mut inputs: Vec<BasicValueEnum<'ctx>> = Vec::new();
        let (mut out_constraints, mut in_constraints) = (Vec::new(), Vec::new());
        let mut stored: Vec<(&Slot, Val)> = Vec::new();
        // The placeholder of each register LLVM chooses: its output, or else its input.
        let mut chosen: Vec<(&Slot, Result<usize, usize>)> = Vec::new();
        let vector = self.ctx.i8_type().vec_type(16);
        let context = if built.context_register.is_some() {
            Some(self.entry_alloca(st, u64::from(built.context_size), 64)?)
        } else {
            None
        };

        // A fixed register goes in and comes out, so LLVM keeps nothing else there. One it
        // chooses is written only if the block writes it, and read only if the block reads
        // what it held. Every output is early-clobber: the block may write it before it has
        // read the other inputs.
        for (slot, &arg) in built.slots.iter().zip(&asm.args) {
            let address = self.get_ptr(st, arg)?;

            if let Some(offset) = slot.context {
                let context = context.ok_or("a context slot without a context register")?;

                self.asm_context_in(context, offset, slot, address)?;

                continue;
            }

            let register = usize::from(slot.register);
            let class = if slot.free {
                if slot.bank == Bank::Gpr {
                    "r"
                } else {
                    "x"
                }
                .to_owned()
            } else if slot.bank == Bank::Gpr {
                format!("{{{}}}", GPR[register])
            } else {
                format!("{{xmm{register}}}")
            };

            if !slot.written && slot.free {
                chosen.push((slot, Err(inputs.len())));
                in_constraints.push(class);
                inputs.push(self.asm_load(slot, address)?);

                continue;
            }

            let output = outputs.len();

            if slot.free {
                chosen.push((slot, Ok(output)));
            }

            out_constraints.push(format!("=&{class}"));
            outputs.push(if slot.bank == Bank::Gpr {
                self.ctx.i64_type().into()
            } else {
                vector.into()
            });

            if slot.live_in || !slot.free {
                in_constraints.push(output.to_string());
                inputs.push(self.asm_load(slot, address)?);
            }

            stored.push((slot, arg));
        }

        if let (Some(context), Some(register)) = (context, built.context_register) {
            in_constraints.push(format!("{{{}}}", GPR[usize::from(register)]));
            inputs.push(context.into());
        }

        let first_input = outputs.len();
        let names = |is_vector: bool, register: u8, bytes: u16| {
            let (slot, place) = chosen.iter().find(|(slot, _)| {
                (slot.bank == Bank::Vec) == is_vector && slot.register == register
            })?;
            let number = match *place {
                Ok(output) => output,
                Err(input) => first_input + input,
            };
            let width = match (slot.bank, bytes) {
                (Bank::Gpr, 1) => "b",
                (Bank::Gpr, 2) => "w",
                (Bank::Gpr, 4) => "k",
                (Bank::Gpr, _) => "q",
                (_, 32) => "t",
                (_, 64) => "g",
                _ => "x",
            };

            Some(format!("${{{number}:{width}}}"))
        };
        let text = jaic_asm::x64::block::text(built, has_avx, &names);
        let mut constraints = out_constraints;

        constraints.append(&mut in_constraints);

        for slot in built
            .slots
            .iter()
            .filter(|s| s.context.is_some() && s.bank != Bank::Gpr)
        {
            let class = match slot.bank {
                Bank::Mask => "k",
                Bank::Mmx => "mm",
                _ => "xmm",
            };

            constraints.push(format!("~{{{class}{}}}", slot.register));
        }

        if built.memory {
            constraints.push("~{memory}".into());
        }

        constraints.extend(["~{dirflag}", "~{fpsr}", "~{flags}"].map(String::from));

        let effects = Effects {
            // The block reads and writes its context through a pointer.
            memory: built.memory || context.is_some(),
            always: built.effects,
        };
        let out = self.inline_as(
            InlineAsmDialect::Intel,
            &text,
            &constraints.join(","),
            &outputs,
            &inputs,
            effects,
        )?;

        for ((slot, arg), value) in stored.into_iter().zip(out) {
            if slot.written {
                self.asm_store(slot, value, self.get_ptr(st, arg)?)?;
            }
        }

        if let Some(context) = context {
            self.asm_context_out(context, built, st, &asm.args)?;
        }

        Ok(())
    }

    /// An `#asm ARM64` block: its words as they are, each variable in the register they name.
    fn arm64_block(&self, st: &FnState<'ctx>, asm: &AsmInst, built: &a64::Block) -> R<()> {
        if !self.arch.is_aarch64() {
            return Err("an `#asm ARM64` block requires an arm64 target".into());
        }

        let mut outputs: Vec<BasicTypeEnum<'ctx>> = Vec::new();
        let mut inputs: Vec<BasicValueEnum<'ctx>> = Vec::new();
        let (mut out_constraints, mut in_constraints) = (Vec::new(), Vec::new());
        let mut stored = Vec::new();
        let vector = self.ctx.i8_type().vec_type(16);

        for (slot, &arg) in built.slots.iter().zip(&asm.args) {
            let address = self.get_ptr(st, arg)?;
            let (name, ty): (String, BasicTypeEnum<'ctx>) = if slot.bank == Bank::Vec {
                (format!("v{}", slot.register), vector.into())
            } else {
                (format!("x{}", slot.register), self.ctx.i64_type().into())
            };
            // The x86 shape of a slot, which the loads and stores go by.
            let shape = Slot {
                bank: slot.bank,
                bytes: slot.bytes.min(16),
                signed: slot.signed,
                register: slot.register,
                width: slot.bytes.min(if slot.bank == Bank::Vec {
                    16
                } else {
                    8
                }),
                written: slot.written,
                clears_above: false,
                context: None,
                free: false,
                live_in: slot.live_in,
            };

            // A register the block writes is an output, so nothing else is kept there.
            if !slot.written {
                in_constraints.push(format!("{{{name}}}"));
                inputs.push(self.asm_load(&shape, address)?);

                continue;
            }

            let output = outputs.len();

            out_constraints.push(format!("=&{{{name}}}"));
            outputs.push(ty);

            if slot.live_in {
                in_constraints.push(output.to_string());
                inputs.push(self.asm_load(&shape, address)?);
            }

            stored.push((shape, arg));
        }

        let text: String = built
            .body
            .iter()
            .map(|op| format!(".inst {:#010x}\n", op.word))
            .collect();
        let mut constraints = out_constraints;

        constraints.append(&mut in_constraints);

        if built.memory {
            constraints.push("~{memory}".into());
        }

        constraints.push("~{cc}".into());

        let effects = Effects {
            memory: built.memory,
            always: built.effects,
        };
        let out = self.inline(&text, &constraints.join(","), &outputs, &inputs, effects)?;

        for ((shape, arg), value) in stored.into_iter().zip(out) {
            self.asm_store(&shape, value, self.get_ptr(st, arg)?)?;
        }

        Ok(())
    }

    /// A slot's value as its register holds it, from its storage at `address`.
    fn asm_load(&self, slot: &Slot, address: PointerValue<'ctx>) -> R<BasicValueEnum<'ctx>> {
        let b = &self.builder;
        let load = |ty: BasicTypeEnum<'ctx>| -> R<BasicValueEnum<'ctx>> {
            let value = b.build_load(ty, address, "")?;

            if let Some(load) = value.as_instruction_value() {
                let _ = load.set_alignment(1);
            }

            Ok(value)
        };

        if slot.bank == Bank::Gpr {
            let value = load(self.asm_int(slot.bytes.min(8)).into())?.into_int_value();
            let wide = self.ctx.i64_type();

            return Ok(if slot.bytes >= 8 {
                value.into()
            } else if slot.signed {
                b.build_int_s_extend(value, wide, "")?.into()
            } else {
                b.build_int_z_extend(value, wide, "")?.into()
            });
        }

        let vector = self.ctx.i8_type().vec_type(16);

        if slot.bytes >= 16 {
            return load(vector.into());
        }

        let value = load(self.asm_int(slot.bytes).into())?.into_int_value();
        let wide = b.build_int_z_extend(value, self.ctx.i128_type(), "")?;

        Ok(b.build_bit_cast(wide, vector, "")?)
    }

    /// Stores what a slot's register holds after the block.
    fn asm_store(
        &self,
        slot: &Slot,
        value: BasicValueEnum<'ctx>,
        address: PointerValue<'ctx>,
    ) -> R<()> {
        let b = &self.builder;
        let width = slot.width.min(slot.bytes);
        let value: BasicValueEnum<'ctx> = if slot.bank == Bank::Gpr {
            if width >= 8 {
                value
            } else {
                b.build_int_truncate(value.into_int_value(), self.asm_int(width), "")?
                    .into()
            }
        } else if width >= 16 {
            value
        } else {
            let wide = b
                .build_bit_cast(value, self.ctx.i128_type(), "")?
                .into_int_value();

            b.build_int_truncate(wide, self.asm_int(width), "")?.into()
        };
        let store = b.build_store(address, value)?;
        let _ = store.set_alignment(1);

        if slot.clears_above && slot.bytes > width {
            self.asm_clear(address, width, slot.bytes - width)?;
        }

        Ok(())
    }

    fn asm_int(&self, bytes: u16) -> IntType<'ctx> {
        match bytes {
            1 => self.ctx.i8_type(),
            2 => self.ctx.i16_type(),
            4 => self.ctx.i32_type(),
            _ => self.ctx.i64_type(),
        }
    }

    fn asm_clear(&self, address: PointerValue<'ctx>, from: u16, count: u16) -> R<()> {
        let at = self.gep_const(address, u64::from(from))?;
        let count = self.ctx.i64_type().const_int(u64::from(count), false);

        self.builder
            .build_memset(at, 1, self.ctx.i8_type().const_zero(), count)?;
        Ok(())
    }

    /// Puts a `ymm`, `zmm`, mask or MMX value where the block loads it from.
    fn asm_context_in(
        &self,
        context: PointerValue<'ctx>,
        offset: u32,
        slot: &Slot,
        address: PointerValue<'ctx>,
    ) -> R<()> {
        let at = self.gep_const(context, u64::from(offset))?;
        let have = slot.bytes.min(64);
        let count = |n: u16| self.ctx.i64_type().const_int(u64::from(n), false);

        self.builder
            .build_memset(at, 1, self.ctx.i8_type().const_zero(), count(64))?;
        self.builder.build_memcpy(at, 1, address, 1, count(have))?;
        Ok(())
    }

    /// Copies the context slots the block wrote back to their variables.
    fn asm_context_out(
        &self,
        context: PointerValue<'ctx>,
        built: &Block,
        st: &FnState<'ctx>,
        args: &[Val],
    ) -> R<()> {
        let count = |n: u16| self.ctx.i64_type().const_int(u64::from(n), false);

        for (slot, &arg) in built.slots.iter().zip(args) {
            let Some(offset) = slot.context.filter(|_| slot.written) else {
                continue;
            };
            let address = self.get_ptr(st, arg)?;
            let width = slot.width.min(slot.bytes);
            let at = self.gep_const(context, u64::from(offset))?;

            self.builder.build_memcpy(address, 1, at, 1, count(width))?;

            if slot.clears_above && slot.bytes > width {
                self.asm_clear(address, width, slot.bytes - width)?;
            }
        }

        Ok(())
    }

    /// A SHA instruction of `Extensions/SIMD` on a procedure without the feature, on the
    /// 16-byte values at `ptrs` (destination, then the sources).
    pub(super) fn x86_sha_asm(&self, op: X86Sha, ptrs: &[PointerValue<'ctx>]) -> R<()> {
        let (text, constraints) = match op {
            X86Sha::Sha1Rnds4(n) => (format!("sha1rnds4 $${}, $2, $0", n & 3), "=x,0,x"),
            X86Sha::Sha1Nexte => ("sha1nexte $2, $0".into(), "=x,0,x"),
            X86Sha::Sha1Msg1 => ("sha1msg1 $2, $0".into(), "=x,0,x"),
            X86Sha::Sha1Msg2 => ("sha1msg2 $2, $0".into(), "=x,0,x"),
            // The round keys are the implicit `xmm0`.
            X86Sha::Sha256Rnds2 => ("sha256rnds2 %xmm0, $2, $0".into(), "=x,0,x,{xmm0}"),
            X86Sha::Sha256Msg1 => ("sha256msg1 $2, $0".into(), "=x,0,x"),
            X86Sha::Sha256Msg2 => ("sha256msg2 $2, $0".into(), "=x,0,x"),
        };
        let bytes = self.ctx.i8_type().vec_type(16);
        let mut inputs = Vec::with_capacity(3);

        for &source in &ptrs[1..=op.sources()] {
            let v = self.builder.build_load(bytes, source, "")?;

            if let Some(load) = v.as_instruction_value() {
                let _ = load.set_alignment(1);
            }

            inputs.push(v);
        }

        let out = self.inline(
            &text,
            constraints,
            &[bytes.into()],
            &inputs,
            Effects::default(),
        )?;
        let store = self.builder.build_store(ptrs[0], out[0])?;
        let _ = store.set_alignment(1);

        Ok(())
    }

    /// Calls the inline assembly `text` and returns its outputs.
    fn inline(
        &self,
        text: &str,
        constraints: &str,
        outputs: &[BasicTypeEnum<'ctx>],
        inputs: &[BasicValueEnum<'ctx>],
        effects: Effects,
    ) -> R<Vec<BasicValueEnum<'ctx>>> {
        let att = InlineAsmDialect::ATT;

        self.inline_as(att, text, constraints, outputs, inputs, effects)
    }

    fn inline_as(
        &self,
        dialect: InlineAsmDialect,
        text: &str,
        constraints: &str,
        outputs: &[BasicTypeEnum<'ctx>],
        inputs: &[BasicValueEnum<'ctx>],
        effects: Effects,
    ) -> R<Vec<BasicValueEnum<'ctx>>> {
        let params: Vec<BasicMetadataTypeEnum<'ctx>> =
            inputs.iter().map(|v| v.get_type().into()).collect();
        let ty = match outputs {
            [] => self.ctx.void_type().fn_type(&params, false),
            [one] => one.fn_type(&params, false),
            many => self.ctx.struct_type(many, false).fn_type(&params, false),
        };
        // An assembly call without outputs is only there for its effects.
        let asm = self.ctx.create_inline_asm(
            ty,
            text.into(),
            constraints.into(),
            effects.always || outputs.is_empty(),
            false,
            Some(dialect),
            false,
        );
        let args: Vec<BasicMetadataValueEnum<'ctx>> = inputs.iter().map(|&v| v.into()).collect();
        let call = self.builder.build_indirect_call(ty, asm, &args, "")?;

        if !effects.memory && !effects.always {
            for name in ["memory", "nounwind", "willreturn"] {
                // `memory(none)` is the value 0.
                let kind = Attribute::get_named_enum_kind_id(name);

                call.add_attribute(
                    AttributeLoc::Function,
                    self.ctx.create_enum_attribute(kind, 0),
                );
            }
        }

        match outputs.len() {
            0 => Ok(vec![]),
            1 => Ok(vec![
                basic(call).ok_or("the instruction produced no value")?,
            ]),
            n => {
                let value = basic(call)
                    .ok_or("the instruction produced no value")?
                    .into_struct_value();

                (0..n as u32)
                    .map(|i| {
                        self.builder
                            .build_extract_value(value, i, "")
                            .map_err(Into::into)
                    })
                    .collect()
            }
        }
    }
}
