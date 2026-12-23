//! The x86-64 instructions an `#asm` block names (`Intrinsic::X86Inst`), as inline assembly.
//!
//! Inline assembly holds exactly the instruction and needs no target feature, so the rest of the
//! procedure (and, for an `#expand` macro, of its caller) stays code for the build's CPU, which
//! the program may guard with its own `cpuid` check. Feature attributes and `llvm.x86.*`
//! intrinsics would let LLVM use the extension anywhere in the function. The assembly is
//! AT&T, which names the sources before the destination.
use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::types::{BasicMetadataTypeEnum, BasicType, BasicTypeEnum};
use inkwell::values::{BasicMetadataValueEnum, BasicValue, BasicValueEnum, PointerValue};
use jaic::ir::{Ty, X86Inst, X86Sha};

use super::inst::basic;
use super::{Backend, R};

/// What an inline-assembly instruction does besides computing its results.
#[derive(Clone, Copy, PartialEq)]
enum Effect {
    /// Only its operands: LLVM may merge two of them.
    Pure,
    /// Reads or writes memory through an address operand.
    Memory,
}

impl<'ctx> Backend<'ctx, '_> {
    pub(super) fn x86_inst(
        &self,
        op: X86Inst,
        ty: Ty,
        args: &[BasicValueEnum<'ctx>],
    ) -> R<Vec<BasicValueEnum<'ctx>>> {
        use X86Inst as X;

        if !self.arch.is_x86_64() {
            return Err(format!("the `#asm` instruction {op:?} requires an x86-64 target").into());
        }

        let int = |i: usize| self.as_int(args[i]).map(BasicValueEnum::from);
        let of = |ty: Ty| self.ll(ty);
        // One output in a register, the listed inputs in registers, `flags` clobbered.
        let simple = |text: &str, inputs: &[BasicValueEnum<'ctx>]| {
            let constraints = format!("=r{},~{{flags}}", ",r".repeat(inputs.len()));

            self.inline(text, &constraints, &[of(ty)], inputs, Effect::Pure)
        };

        match op {
            X::Popcnt => simple("popcnt $1, $0", &[int(0)?]),
            X::Lzcnt => simple("lzcnt $1, $0", &[int(0)?]),
            X::Tzcnt => simple("tzcnt $1, $0", &[int(0)?]),
            X::Blsr => simple("blsr $1, $0", &[int(0)?]),
            X::Blsi => simple("blsi $1, $0", &[int(0)?]),
            X::Blsmsk => simple("blsmsk $1, $0", &[int(0)?]),
            X::Andn => simple("andn $2, $1, $0", &[int(0)?, int(1)?]),
            X::Bextr => simple("bextr $2, $1, $0", &[int(0)?, int(1)?]),
            X::Bzhi => simple("bzhi $2, $1, $0", &[int(0)?, int(1)?]),
            X::Pdep => simple("pdep $2, $1, $0", &[int(0)?, int(1)?]),
            X::Pext => simple("pext $2, $1, $0", &[int(0)?, int(1)?]),
            X::Shlx => simple("shlx $2, $1, $0", &[int(0)?, int(1)?]),
            X::Shrx => simple("shrx $2, $1, $0", &[int(0)?, int(1)?]),
            X::Sarx => simple("sarx $2, $1, $0", &[int(0)?, int(1)?]),
            X::Rorx(n) => simple(&format!("rorx $${n}, $1, $0"), &[int(0)?]),
            // The other factor is in `rdx`; the outputs are the high and low halves.
            X::Mulx => self.inline(
                "mulx $3, $1, $0",
                "=r,=r,{dx},r",
                &[of(ty), of(ty)],
                &[int(0)?, int(1)?],
                Effect::Pure,
            ),
            X::Crc32 => {
                let (suffix, dst) = match ty {
                    Ty::I8 => ("b", "$0"),
                    Ty::I16 => ("w", "$0"),
                    Ty::I32 => ("l", "$0"),
                    _ => ("q", "${0:q}"),
                };

                self.inline(
                    &format!("crc32{suffix} $2, {dst}"),
                    "=r,0,r",
                    &[of(Ty::I32)],
                    &[int(0)?, int(1)?],
                    Effect::Pure,
                )
            }
            // The carry comes in a byte: adding -1 (`adcx`) sets CF, and adding 127 (`adox`) OF,
            // when that byte is 1.
            X::Adcx | X::Adox => {
                let text = if op == X::Adcx {
                    "addb $$-1, $1\n\tadcx $3, $0\n\tsetc $1"
                } else {
                    "addb $$127, $1\n\tadox $3, $0\n\tseto $1"
                };

                self.inline(
                    text,
                    "=r,=&q,0,r,1,~{flags}",
                    &[of(ty), of(Ty::I8)],
                    &[int(0)?, int(1)?, int(2)?],
                    Effect::Pure,
                )
            }
            X::MovbeLoad => self.inline(
                "movbe ($1), $0",
                "=r,r,~{memory}",
                &[of(ty)],
                &[int(0)?],
                Effect::Memory,
            ),
            X::MovbeStore => self.inline(
                "movbe $1, ($0)",
                "r,r,~{memory}",
                &[],
                &[int(0)?, int(1)?],
                Effect::Memory,
            ),
            X::Aesenc => self.x86_block("aesenc $2, $0", args),
            X::Aesenclast => self.x86_block("aesenclast $2, $0", args),
            X::Aesdec => self.x86_block("aesdec $2, $0", args),
            X::Aesdeclast => self.x86_block("aesdeclast $2, $0", args),
            X::Aesimc => self.x86_block("aesimc $1, $0", args),
            X::Aeskeygenassist(n) => {
                self.x86_block(&format!("aeskeygenassist $${n}, $1, $0"), args)
            }
            X::Pclmulqdq(n) => self.x86_block(&format!("pclmulqdq $${n}, $2, $0"), args),
        }
    }

    /// A SHA instruction an `#asm SHA` block names, on the 16-byte values at `ptrs`
    /// (destination, then the sources).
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
        let args: Vec<BasicValueEnum<'ctx>> =
            ptrs[..=op.sources()].iter().map(|&p| p.into()).collect();

        self.x86_vector(&text, constraints, &args)
    }

    /// A 16-byte instruction: `(dst, a)` or `(dst, a, b)`, addresses. With two sources the first
    /// is also the destination register. Gives 1: the instruction ran.
    fn x86_block(&self, text: &str, args: &[BasicValueEnum<'ctx>]) -> R<Vec<BasicValueEnum<'ctx>>> {
        let constraints = if args.len() == 3 {
            "=x,0,x"
        } else {
            "=x,x"
        };

        self.x86_vector(text, constraints, args)?;
        Ok(vec![self.ctx.i8_type().const_int(1, false).into()])
    }

    /// An instruction on vector registers: loads the 16-byte values at the addresses after the
    /// first and stores the result at the first.
    fn x86_vector(&self, text: &str, constraints: &str, args: &[BasicValueEnum<'ctx>]) -> R<()> {
        let bytes = self.ctx.i8_type().vec_type(16);
        let address = |i: usize| {
            self.coerce(args[i], Ty::Ptr)
                .map(|v| v.into_pointer_value())
        };
        let mut inputs = Vec::with_capacity(3);

        for i in 1..args.len() {
            let v = self.builder.build_load(bytes, address(i)?, "")?;

            if let Some(load) = v.as_instruction_value() {
                let _ = load.set_alignment(1);
            }

            inputs.push(v);
        }

        let out = self.inline(text, constraints, &[bytes.into()], &inputs, Effect::Pure)?;
        let store = self.builder.build_store(address(0)?, out[0])?;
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
        effect: Effect,
    ) -> R<Vec<BasicValueEnum<'ctx>>> {
        let params: Vec<BasicMetadataTypeEnum<'ctx>> =
            inputs.iter().map(|v| v.get_type().into()).collect();
        let ty = match outputs {
            [] => self.ctx.void_type().fn_type(&params, false),
            [one] => one.fn_type(&params, false),
            many => self.ctx.struct_type(many, false).fn_type(&params, false),
        };
        let asm = self.ctx.create_inline_asm(
            ty,
            text.into(),
            constraints.into(),
            effect == Effect::Memory,
            false,
            None,
            false,
        );
        let args: Vec<BasicMetadataValueEnum<'ctx>> = inputs.iter().map(|&v| v.into()).collect();
        let call = self.builder.build_indirect_call(ty, asm, &args, "")?;

        if effect == Effect::Pure {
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
