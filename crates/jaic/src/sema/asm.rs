//! `#asm` blocks.
//!
//! A block keeps its instructions: each line resolves its operands to program variables, declared
//! registers, immediates and addresses, and the block becomes one [`ir::Inst::Asm`]. What each
//! instruction takes, computes and encodes to is the table in `jaic-isa`.
//!
//! - The interpreter computes every instruction, so a block runs at compile time on any machine.
//! - Native backends place the encoded instructions in the program (`jaic_asm::x64::block`).
//! - A declared register (`x: gpr;`, `v: vec;`) is a zeroed local of the enclosing scope. Blocks
//!   are not scopes, so a later block sees what an earlier one left in it.
//! - A variable is loaded into its register when the block starts and stored back when it ends,
//!   if the block writes it.
//! - Flags do not pass between blocks: reading one the block never set is an error.
//! - Memory is read and written through real addressing modes, with no null check.
use std::sync::Arc;

use jaic_isa::x64::block::{
    Bank, Config, ErrorKind, Line, MemoryRef, Source, Variable, copied_inputs, declared_bank,
    takes_vector_register,
};
use jaic_isa::x64::{Instruction, Sem, is_exponential_reciprocal, named, replacement};

use self::features::FEATURES;
pub(super) use self::operands::{AsmReg, REG_CLASSES};
use super::lower::{FnCtx, Operand};
use super::scope::Found;
use super::{Compiler, Result, ScopeId, Span, Value, err, err_help, ir};
use crate::ast::walk::{Node, walk_node};
use crate::ast::{
    AsmBlock, AsmInst, AsmItem, AsmMem, AsmOperand, AsmSize, CodeBody, Expr, ExprKind as E,
};
use crate::diagnostics::Code;
use crate::ir::asm::{AsmBlock as Built, AsmInst as IrAsm, AsmLine, AsmSource};
use crate::ir::{ConvOp, Ty, Val};

mod arm;
pub mod catalog;
mod features;
mod operands;

/// How two operands are known to be the same variable.
#[derive(Debug, PartialEq, Eq)]
enum Key {
    /// A name's declaration.
    Entity(super::EntityId),
    /// A place reached through names (`s.x`, `a[2]`): how it is written without its blanks,
    /// and what each name in it declares. A `Code` operand's `s` is its own scope's `s`.
    Place(String, Vec<Option<super::EntityId>>, Option<ScopeId>),
    /// The address of another key's place, in a register.
    Address(Box<Key>),
    Value(Val),
}

/// `text` without the blanks between its tokens; those in a string literal are part of it.
fn without_blanks(text: &str) -> String {
    let (mut quoted, mut escaped) = (false, false);

    text.chars()
        .filter(|&c| {
            let keep = quoted || !c.is_whitespace();

            if c == '"' && !escaped {
                quoted = !quoted;
            }

            escaped = quoted && c == '\\' && !escaped;
            keep
        })
        .collect()
}

/// The names written in `e`.
fn names_in(e: &Expr) -> Vec<super::Sym> {
    let mut names = Vec::new();

    walk_node(Node::Expr(e), &mut Vec::new(), &mut |node, _| {
        if let Some(E::Ident(name, _)) = node.expr().map(|e| &e.kind) {
            names.push(*name);
        }

        true
    });

    names
}

/// The variables of the block being lowered.
#[derive(Default)]
struct Lowering {
    /// The bytes of the vector register the operand being read can be, if it can be one.
    register_bytes: Option<u16>,
    /// The variables that computed operands of the instruction being read refer to, each with
    /// the operand's place: such an operand is evaluated before the block.
    computed: Vec<(usize, Span)>,
    variables: Vec<Variable>,
    args: Vec<Val>,
    keys: Vec<(Key, usize)>,
    /// Feature `AVX*`.
    vex: bool,
    /// The vector length in bytes of a line without a size.
    length: u16,
}

impl Lowering {
    fn variable(&mut self, key: Key, address: Val, variable: Variable) -> usize {
        if let Some(&(_, at)) = self.keys.iter().find(|(k, _)| *k == key) {
            self.variables[at].natural |= variable.natural;
            return at;
        }

        let at = self.variables.len();

        self.variables.push(variable);
        self.args.push(address);
        self.keys.push((key, at));
        at
    }
}

/// An operand before the line's size is known.
enum Operanded {
    Source(Source),
    /// A float constant: its bits depend on the size it is used at.
    Float(f64),
}

impl Compiler {
    pub(super) fn check_asm(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        block: &AsmBlock,
    ) -> Result<Operand> {
        // `#asm ARM64, ...` is arm64; every other block is x86-64.
        let arm = block
            .features
            .first()
            .is_some_and(|f| f.name.as_str() == "ARM64");
        let (features, known) = if arm {
            (&block.features[1..], arm::FEATURES)
        } else {
            (&block.features[..], FEATURES)
        };

        for feature in features {
            if !known.contains(&feature.name.as_str()) {
                return err(
                    Code::AsmUnsupported,
                    feature.span,
                    format!("unsupported #asm feature modifier `{}`", feature.name),
                );
            }
        }

        let has = |prefix: &str| {
            block
                .features
                .iter()
                .any(|f| f.name.as_str().starts_with(prefix))
        };
        let mut lowering = Lowering {
            register_bytes: None,
            computed: Vec::new(),
            vex: has("AVX"),
            length: if has("AVX512") {
                64
            } else if has("AVX") {
                32
            } else {
                16
            },
            ..Lowering::default()
        };
        let mut lines = Vec::new();
        let mut spans = Vec::new();
        // The first line of the instruction each computed operand belongs to.
        let mut computed = Vec::new();

        self.pr.asm_pins.clear();

        for item in &block.items {
            match item {
                AsmItem::Decl(decl) => self.asm_decl_item(f, scope, decl)?,
                AsmItem::Inst(inst) => {
                    let line = if arm {
                        self.asm_arm_line(f, scope, &mut lowering, inst)?
                    } else {
                        self.asm_line(f, scope, &mut lowering, inst)?
                    };
                    let at = lines.len();

                    computed.extend(lowering.computed.drain(..).map(|(v, span)| (at, v, span)));

                    let copied = if arm {
                        vec![line]
                    } else {
                        self.asm_copies(f, &mut lowering, line)?
                    };

                    for extra in copied {
                        lines.push(extra);
                        spans.push(inst.span);
                    }
                }
            }
        }

        if lines.is_empty() {
            return Ok(Operand::Void);
        }

        // `=== a` asks for a register.
        if arm && !self.pr.asm_pins.is_empty() {
            return err(
                Code::AsmUnsupported,
                block.features[0].span,
                "`===` pins an x86 register; no arm64 instruction here needs a particular one",
            );
        }

        for &(register, address) in &self.pr.asm_pins {
            for (variable, &arg) in lowering.variables.iter_mut().zip(&lowering.args) {
                if arg == address && variable.bank == Bank::Gpr {
                    variable.pin = Some(register);
                }
            }
        }

        let source = AsmSource {
            arm,
            vex: lowering.vex,
            length: lowering.length,
            variables: lowering.variables,
            lines,
        };
        let built = Built::new(source).map_err(|error| {
            let code = match error.kind {
                ErrorKind::Form => Code::AsmNoInstructionForm,
                ErrorKind::Flags => Code::AsmUnsetFlag,
                ErrorKind::Registers => Code::AsmRegisters,
                ErrorKind::Operand => Code::AsmOperandForm,
                ErrorKind::Count => Code::AsmOperandCount,
                ErrorKind::Immediate => Code::AsmImmediate,
                ErrorKind::Mask => Code::AsmMaskOperand,
            };
            let span = spans[error.line];
            let failed: Result<()> = match error.help {
                Some(help) => err_help(code, span, error.message, help),
                None => err(code, span, error.message),
            };

            failed.expect_err("both arms are errors")
        })?;

        Self::asm_check_computed(&built, &computed)?;

        let built = Arc::new(built);

        if let Some(&span) = spans.first() {
            self.pr.asm_spans.insert(Arc::as_ptr(&built) as usize, span);
        }

        f.b.push(ir::Inst::Asm(Box::new(IrAsm {
            block: built,
            args: lowering.args,
        })));
        Ok(Operand::Void)
    }

    /// Refuses an operand computed from a variable that an earlier line writes: it would be
    /// computed from the value of before the block.
    fn asm_check_computed(built: &Built, computed: &[(usize, usize, Span)]) -> Result<()> {
        for &(line, variable, span) in computed {
            if line == 0 {
                continue;
            }

            let mut before = built.source.clone();

            before.lines.truncate(line);

            let writes = Built::new(before).is_ok_and(|b| b.built.writes(variable));

            if writes {
                return err_help(
                    Code::AsmOperandChanged,
                    span,
                    "this operand is computed before the `#asm` block, from a variable the block has already changed",
                    "compute the address or value first, or split the block at this line",
                );
            }
        }

        Ok(())
    }

    /// Records which of the block's variables the computed operand `e` refers to.
    fn asm_note_computed(
        &mut self,
        scope: ScopeId,
        lowering: &mut Lowering,
        e: &Expr,
    ) -> Result<()> {
        if matches!(e.kind, E::Ident(_, _)) {
            return Ok(());
        }

        for name in names_in(e) {
            let Some(id) = self.lookup_entity(scope, name)? else {
                continue;
            };

            if let Some(&(_, at)) = lowering.keys.iter().find(|(k, _)| *k == Key::Entity(id)) {
                lowering.computed.push((at, e.span));
            }
        }

        Ok(())
    }

    /// The key of the place `e`, an operand that is more than a name.
    fn asm_place_key(&mut self, scope: ScopeId, e: &Expr) -> Result<Key> {
        let text = without_blanks(self.src.sources.snippet(e.span));

        let entities = names_in(e)
            .into_iter()
            .map(|name| self.lookup_entity(scope, name))
            .collect::<Result<Vec<_>>>()?;
        // A name `using` brought into scope has no declaration of its own to tell it by.
        let scope = entities.contains(&None).then_some(scope);

        Ok(Key::Place(text, entities, scope))
    }

    /// The instruction a line's mnemonic names.
    fn asm_instruction(inst: &AsmInst) -> Result<&'static Instruction> {
        let name = inst.mnemonic.name.as_str();
        let span = inst.mnemonic.span;

        if let Some(found) = named(name) {
            return Ok(found);
        }

        if let Some(base) = name.strip_prefix("lock_")
            && named(base).is_some()
        {
            return err_help(
                Code::AsmCannotTakeLock,
                span,
                format!("`{base}` cannot take the `lock_` prefix"),
                "`lock_` applies to read-modify-write instructions on memory, such as `lock_add.q [p], x`; remove the prefix",
            );
        }

        if is_exponential_reciprocal(name) {
            return err(
                Code::AsmUnsupported,
                span,
                format!("`{name}` isn't supported: no current processor has AVX-512ER"),
            );
        }

        match replacement(name) {
            Some(closest) => err_help(
                Code::AsmUnsupported,
                span,
                format!("`{name}` is not an x86 instruction"),
                format!("the closest one is `{closest}`"),
            ),
            None => err(
                Code::AsmUnsupported,
                span,
                format!("unsupported #asm instruction `{name}`"),
            ),
        }
    }

    /// The size a `?T` or `?BITS` suffix gives, in bytes.
    fn asm_dynamic_size(&mut self, f: &mut FnCtx, scope: ScopeId, e: &Expr) -> Result<u16> {
        let bits = match self.check_expr(f, scope, e, None)? {
            Operand::Type(t) => self.size_of(t, e.span)? * 8,
            Operand::Const {
                value: Value::Int(v),
                ..
            } => u64::try_from(v).unwrap_or(0),
            _ => {
                return err_help(
                    Code::AsmSizeSuffix,
                    e.span,
                    "the size after `?` must be a type or a number of bits",
                    "write a type such as `mov?s32 x, y` or a bit count such as `mov?32 x, y`",
                );
            }
        };

        match bits {
            8 => Ok(1),
            16 => Ok(2),
            32 => Ok(4),
            64 => Ok(8),
            _ => err_help(
                Code::AsmNoInstructionForm,
                e.span,
                format!("no `#asm` instruction form has a {bits}-bit operand"),
                "the operand size must be 8, 16, 32 or 64 bits",
            ),
        }
    }

    fn asm_line(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        lowering: &mut Lowering,
        inst: &AsmInst,
    ) -> Result<AsmLine> {
        let instruction = Self::asm_instruction(inst)?;
        let vector = matches!(instruction.sem(), Sem::Vector(_));
        let (mut suffix, mut dynamic) = (None, None);

        match &inst.size {
            None => {}
            Some(AsmSize::Dynamic(e)) => {
                if vector {
                    return err(
                        Code::AsmVectorOperand,
                        e.span,
                        "vector instructions take a .x/.y/.z size suffix",
                    );
                }

                dynamic = Some(self.asm_dynamic_size(f, scope, e)?);
            }
            Some(AsmSize::Suffix(s)) => {
                let name = s.name.as_str();
                let general = matches!(name, "b" | "w" | "d" | "q" | "8" | "16" | "32" | "64");

                if !(general || vector && matches!(name, "x" | "y" | "z")) {
                    return err(
                        Code::AsmVectorOperand,
                        s.span,
                        if vector {
                            format!("unknown vector size suffix `.{name}`")
                        } else {
                            format!(
                                "unsupported #asm operand size `.{name}`: an integer instruction \
                                 takes `.b/.w/.d/.q` (`.x/.y/.z` are vector sizes)"
                            )
                        },
                    );
                }

                suffix = Some(name.to_owned());
            }
        }

        // A `name:` takes the register kind its position needs, given the other operands.
        let known: Vec<Option<Bank>> = inst
            .operands
            .iter()
            .map(|o| self.asm_known_bank(scope, o))
            .collect::<Result<_>>()?;
        let length = match suffix.as_deref() {
            Some("x") => 16,
            Some("y") => 32,
            Some("z") => 64,
            _ => lowering.length,
        };
        let mut operands = Vec::with_capacity(inst.operands.len());

        for (position, operand) in inst.operands.iter().enumerate() {
            let operanded = match operand {
                AsmOperand::Decl(d) => {
                    let config = Config {
                        vex: lowering.vex,
                        length: lowering.length,
                    };
                    let wanted = declared_bank(instruction, config, position, &known, length);

                    Operanded::Source(Source::Var(
                        self.asm_register(f, scope, lowering, d, wanted)?,
                    ))
                }
                AsmOperand::Mem(m) => {
                    Operanded::Source(Source::Mem(self.asm_memory(f, scope, lowering, m, vector)?))
                }
                AsmOperand::Shift(_, by) => {
                    return err(
                        Code::AsmOperandForm,
                        by.span,
                        "a shifted operand is arm64: x86 shifts with its own instructions",
                    );
                }
                AsmOperand::Value(e) => {
                    let config = Config {
                        vex: lowering.vex,
                        length: lowering.length,
                    };

                    lowering.register_bytes = (vector
                        && takes_vector_register(
                            instruction,
                            config,
                            inst.operands.len(),
                            position,
                        ))
                    .then_some(length);

                    let value = self.asm_value(f, scope, lowering, e, vector, 0)?;

                    lowering.register_bytes = None;
                    value
                }
            };

            operands.push(match operanded {
                Operanded::Source(source) => source,
                Operanded::Float(value) => {
                    let bits =
                        if matches!(suffix.as_deref(), Some("d" | "32")) || dynamic == Some(4) {
                            u64::from((value as f32).to_bits())
                        } else {
                            value.to_bits()
                        };

                    Source::Imm(bits.cast_signed())
                }
            });
        }

        let mask = match &inst.evex.mask {
            Some((m, zeroing)) => {
                let operanded = match &**m {
                    AsmOperand::Decl(d) => Operanded::Source(Source::Var(self.asm_register(
                        f,
                        scope,
                        lowering,
                        d,
                        Bank::Mask,
                    )?)),
                    AsmOperand::Value(e) => self.asm_value(f, scope, lowering, e, vector, 0)?,
                    AsmOperand::Mem(_) | AsmOperand::Shift(..) => Operanded::Float(0.0),
                };
                let Operanded::Source(Source::Var(v)) = operanded else {
                    return err(Code::AsmMaskOperand, inst.span, "expected a mask register");
                };

                Some((v, *zeroing))
            }
            None => None,
        };

        let round = inst.evex.round.map(|mode| match mode {
            Some('d') => 1,
            Some('u') => 2,
            Some('z') => 3,
            _ => 0,
        });

        Ok(AsmLine {
            round,
            condition: None,
            shift: None,
            name: instruction.name.clone(),
            written: inst.mnemonic.name.as_str().to_owned(),
            suffix,
            dynamic,
            operands,
            mask,
        })
    }

    /// `line`, after the moves it needs first: an input the instruction takes in one register
    /// while it writes the same variable in another, and a string compare's first operand in
    /// memory, which the processor takes only in a register.
    fn asm_copies(
        &mut self,
        f: &mut FnCtx,
        lowering: &mut Lowering,
        mut line: AsmLine,
    ) -> Result<Vec<AsmLine>> {
        let copied = named(&line.name).map_or_else(Vec::new, |instruction| {
            copied_inputs(&Line {
                instruction,
                written: &line.written,
                suffix: line.suffix.as_deref(),
                dynamic: line.dynamic,
                operands: line.operands.clone(),
                mask: line.mask,
                round: line.round,
            })
        });
        let mut out = Vec::new();
        let temporary = |f: &mut FnCtx, lowering: &mut Lowering, bank, bytes: u16| {
            let address = f.b.alloca(u64::from(bytes), 8);
            let key = Key::Value(address);
            let variable = Variable {
                bank,
                bytes,
                signed: false,
                natural: false,
                pin: None,
            };

            lowering.variable(key, address, variable)
        };
        let moved = |name: &str, suffix: &str, operands| AsmLine {
            name: name.into(),
            written: name.into(),
            suffix: Some(suffix.into()),
            dynamic: None,
            operands,
            mask: None,
            round: None,
            condition: None,
            shift: None,
        };

        // No processor moves 32 bits from one vector register to another, which is what `movd`
        // between two float variables asks for: copy the register and shift the rest out.
        if matches!(line.name.as_str(), "movd" | "vmovd")
            && let [to, from] = line.operands[..]
            && [to, from]
                .iter()
                .all(|o| matches!(*o, Source::Var(v) if lowering.variables[v].bank == Bank::Vec))
        {
            out.push(moved("movaps", "x", vec![to, from]));
            out.push(moved("pslldq", "x", vec![to, Source::Imm(12)]));
            out.push(moved("psrldq", "x", vec![to, Source::Imm(12)]));

            return Ok(out);
        }

        for position in copied {
            let source = line.operands[position];
            let copy = temporary(f, lowering, Bank::Gpr, 8);

            out.push(moved("mov", "q", vec![Source::Var(copy), source]));
            line.operands[position] = Source::Var(copy);
        }

        // The strings and the immediate are the last three operands; the first string must be
        // in a register.
        if line.name.contains("pcmp")
            && line.name.contains("str")
            && let Some(first) = line.operands.len().checked_sub(3)
            && let source @ Source::Mem(_) = line.operands[first]
        {
            let copy = temporary(f, lowering, Bank::Vec, 16);

            out.push(moved("movdqu", "x", vec![Source::Var(copy), source]));
            line.operands[first] = Source::Var(copy);
        }

        out.push(line);
        Ok(out)
    }

    /// The register kind of an operand that already has one.
    fn asm_known_bank(&mut self, scope: ScopeId, operand: &AsmOperand) -> Result<Option<Bank>> {
        Ok(match operand {
            AsmOperand::Value(e) => self.asm_reg_named(scope, e)?.map(|(kind, _)| kind.bank()),
            AsmOperand::Decl(d) => d
                .class
                .and_then(|c| {
                    REG_CLASSES
                        .iter()
                        .find(|(name, _)| *name == c.name.as_str())
                })
                .map(|(_, kind)| kind.bank()),
            AsmOperand::Mem(_) | AsmOperand::Shift(..) => None,
        })
    }

    /// The variable of a register declared where it is used.
    fn asm_register(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        lowering: &mut Lowering,
        decl: &crate::ast::AsmDecl,
        wanted: Bank,
    ) -> Result<usize> {
        let class = match wanted {
            Bank::Gpr => "gpr",
            Bank::Vec => "vec",
            Bank::Mmx => "str",
            Bank::Mask => "omr",
        };
        let (kind, address) = self.asm_declare(f, scope, decl, class)?;
        let key = self
            .lookup_entity(scope, decl.name.name)?
            .map_or(Key::Value(address), Key::Entity);

        Ok(lowering.variable(key, address, kind.variable()))
    }

    fn lookup_entity(
        &mut self,
        scope: ScopeId,
        name: super::Sym,
    ) -> Result<Option<super::EntityId>> {
        Ok(match self.lookup_full(scope, name)? {
            Found::Entities(ids) => ids.last().copied(),
            Found::Using(..) => None,
        })
    }

    /// The variable for a value of type `ty` stored at `address`.
    #[expect(clippy::too_many_arguments, reason = "one place's description")]
    fn asm_place(
        &mut self,
        f: &mut FnCtx,
        lowering: &mut Lowering,
        key: Key,
        ty: super::TypeId,
        address: Val,
        vector: bool,
        span: Span,
    ) -> Result<Operanded> {
        self.note_opened(ty);

        let signed = self.ty.types.int_info(ty).is_some_and(|(_, s)| s);
        let variable = |bank, bytes: u64| Variable {
            bank,
            bytes: u16::try_from(bytes).unwrap_or(u16::MAX),
            signed,
            natural: true,
            pin: None,
        };
        let at = match self.ir_ty(ty) {
            Some(t) if !t.is_float() => {
                let bytes = self.size_of(ty, span)?;

                lowering.variable(key, address, variable(Bank::Gpr, bytes))
            }
            // A float variable is the low bytes of a vector register.
            Some(_) if vector => {
                let bytes = self.size_of(ty, span)?;

                lowering.variable(key, address, variable(Bank::Vec, bytes))
            }
            Some(_) => {
                return err(
                    Code::AsmVectorOperand,
                    span,
                    "a floating-point variable is a vector register in #asm: it is an operand of vector instructions \
                     (`addss x, y`) and of `movd`/`movq`, not of integer instructions",
                );
            }
            // An array or union value the size of the vector register the instruction takes
            // here is that register.
            None if vector
                && lowering
                    .register_bytes
                    .is_some_and(|b| self.size_of(ty, span).is_ok_and(|s| s == u64::from(b))) =>
            {
                let bytes = self.size_of(ty, span)?;

                lowering.variable(key, address, variable(Bank::Vec, bytes))
            }
            // Any other array or vector value in a vector instruction is memory at its address.
            None if vector => {
                let base = self.asm_address_of(f, lowering, key, address);

                return Ok(Operanded::Source(Source::Mem(MemoryRef {
                    base: Some(base),
                    ..MemoryRef::default()
                })));
            }
            None => {
                return err_help(
                    Code::AsmOperandType,
                    span,
                    format!(
                        "an `#asm` operand cannot have the type `{}`",
                        self.ty.types.name(ty)
                    ),
                    "use a number, bool or pointer variable; name a member or an element to reach a scalar inside it",
                );
            }
        };

        Ok(Operanded::Source(Source::Var(at)))
    }

    /// A register holding `address`.
    fn asm_address_of(
        &mut self,
        f: &mut FnCtx,
        lowering: &mut Lowering,
        key: Key,
        address: Val,
    ) -> usize {
        let key = Key::Address(Box::new(key));

        if let Some(&(_, at)) = lowering.keys.iter().find(|(k, _)| *k == key) {
            return at;
        }

        let slot = f.b.alloca(8, 8);
        let number = f.b.conv(ConvOp::Bitcast, Ty::Ptr, Ty::I64, address);

        f.b.store(Ty::I64, slot, number);
        lowering.variable(
            key,
            slot,
            Variable {
                bank: Bank::Gpr,
                bytes: 8,
                signed: false,
                natural: false,
                pin: None,
            },
        )
    }

    /// A variable or constant named in an operand position.
    fn asm_value(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        lowering: &mut Lowering,
        e: &Expr,
        vector: bool,
        depth: u32,
    ) -> Result<Operanded> {
        if let Some((kind, address)) = self.asm_reg_named(scope, e)? {
            let key = match &e.kind {
                E::Ident(name, _) => self
                    .lookup_entity(scope, *name)?
                    .map_or(Key::Value(address), Key::Entity),
                _ => Key::Value(address),
            };

            return Ok(Operanded::Source(Source::Var(lowering.variable(
                key,
                address,
                kind.variable(),
            ))));
        }

        let source = |value: i128| {
            // A constant past `s64` is its bits.
            Ok(Operanded::Source(Source::Imm(value as i64)))
        };

        let operand = self.check_expr(f, scope, e, None)?;

        if matches!(operand, Operand::Place { .. } | Operand::Value { .. }) {
            self.asm_note_computed(scope, lowering, e)?;
        }

        match operand {
            Operand::Place {
                ty,
                addr,
            } => {
                let key = match &e.kind {
                    E::Ident(name, _) => self
                        .lookup_entity(scope, *name)?
                        .map_or(Key::Value(addr), Key::Entity),
                    _ => self.asm_place_key(scope, e)?,
                };

                self.asm_place(f, lowering, key, ty, addr, vector, e.span)
            }
            Operand::Const {
                value: Value::Code(code),
                ..
            } => {
                // An explicitly quoted Code expression keeps its lexical scope.
                if depth > 8 {
                    return err_help(
                        Code::AsmRegisterArgumentNested,
                        e.span,
                        "this `#asm` operand is a Code value that refers to other Code values too many times",
                        "pass the variable directly, or shorten the chain of `#code` constants",
                    );
                }

                let body = self.pr.codes[code.0 as usize].clone();
                let code_scope = self.pr.code_scopes[code.0 as usize];

                match &*body {
                    CodeBody::Expr(inner) | CodeBody::Null(inner) => {
                        self.asm_value(f, code_scope, lowering, inner, vector, depth + 1)
                    }
                    CodeBody::Block(_) | CodeBody::Stmt(_) => err_help(
                        Code::AsmOperandMustVariableConstant,
                        e.span,
                        "an `#asm` operand cannot be a code block",
                        "pass a Code value holding a single variable or constant",
                    ),
                }
            }
            Operand::Const {
                value, ..
            } => match value {
                Value::Int(v) => source(v),
                Value::Float(v) => Ok(Operanded::Float(v.value())),
                Value::Bool(v) => source(i128::from(v)),
                Value::Null => source(0),
                _ => err_help(
                    Code::AsmOperandMustVariableConstant,
                    e.span,
                    "this constant cannot be an `#asm` operand",
                    "use a variable, or an integer, float, bool or `null` constant",
                ),
            },
            // A computed value: usable as a source (the temporary absorbs writes).
            other @ Operand::Value {
                ..
            } => {
                let span = e.span;
                let (ty, val) = self.rvalue(f, other, span)?;
                let address = self.spill(f, ty, val, span)?;

                self.asm_place(f, lowering, Key::Value(address), ty, address, vector, span)
            }
            _ => err_help(
                Code::AsmOperandMustVariableConstant,
                e.span,
                "an `#asm` operand must be a variable or a constant",
                "use a variable, or an integer, float, bool or `null` constant; a type, procedure or call has no value here",
            ),
        }
    }

    /// `[base + index*scale +/- disp]`, in the forms the processor addresses.
    fn asm_memory(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        lowering: &mut Lowering,
        m: &AsmMem,
        vector: bool,
    ) -> Result<MemoryRef> {
        let mut memory = MemoryRef {
            broadcast: m.broadcast,
            ..MemoryRef::default()
        };
        let mut displacement: i128 = 0;
        let unaddressable = |span| {
            err_help::<MemoryRef>(
                Code::AsmMemoryOperandTerm,
                span,
                "a memory operand is at most a base, an index times 1, 2, 4 or 8, and a constant",
                "compute the rest of the address first, such as with `lea`",
            )
        };

        for term in &m.terms {
            let scale = match &term.scale {
                Some(e) => match self.asm_value(f, scope, lowering, e, false, 0)? {
                    Operanded::Source(Source::Imm(s)) => i128::from(s),
                    _ => {
                        return err_help(
                            Code::AsmScaleMemoryOperand,
                            e.span,
                            "the scale of a memory operand must be a constant",
                            "multiply an index by a constant such as 1, 2, 4 or 8, as in `[base + index*8]`",
                        );
                    }
                },
                None => 1,
            };
            let sign = if term.negate {
                -1
            } else {
                1
            };
            // A vector of indices, for a gather or a scatter.
            let indices = matches!(
                self.asm_reg_named(scope, &term.value)?,
                Some((AsmReg::Vec, _))
            );

            match self.asm_value(f, scope, lowering, &term.value, indices, 0)? {
                Operanded::Source(Source::Imm(c)) => {
                    displacement += i128::from(c) * scale * sign;
                }
                Operanded::Source(Source::Var(v)) => {
                    if lowering.variables[v].bank != Bank::Gpr && !(vector && indices) {
                        return err_help(
                            Code::AsmMemoryOperandTerm,
                            term.value.span,
                            "a memory operand term must be an integer variable or constant",
                            "write the address as integer variables and constants, as in `[base + index*8 + 16]`",
                        );
                    }

                    let scale = u8::try_from(scale).unwrap_or(0);

                    match scale {
                        _ if term.negate => return unaddressable(term.value.span),
                        1 if memory.base.is_none() && !indices => memory.base = Some(v),
                        1 | 2 | 4 | 8 if memory.index.is_none() => memory.index = Some((v, scale)),
                        3 | 5 | 9 if memory.base.is_none() && memory.index.is_none() => {
                            memory.base = Some(v);
                            memory.index = Some((v, scale - 1));
                        }
                        _ => return unaddressable(term.value.span),
                    }
                }
                _ => {
                    return err_help(
                        Code::AsmMemoryOperandTerm,
                        term.value.span,
                        "a memory operand term must be an integer variable or constant",
                        "write the address as integer variables and constants, as in `[base + index*8 + 16]`",
                    );
                }
            }
        }

        memory.disp = match i32::try_from(displacement) {
            Ok(disp) => disp,
            Err(_) => return unaddressable(m.span),
        };
        Ok(memory)
    }
}
