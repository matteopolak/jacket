//! Declared registers and register operand types.
use jaic_isa::x64::block::{Bank, Variable};

use crate::ast::{AsmDecl, AsmPin, Expr, ExprKind as E};
use crate::diagnostics::{Code, Data};
use crate::ir::Val;
use crate::sema::ProcState;
use crate::sema::lower::FnCtx;
use crate::sema::scope::{EntityKind, Found};
use crate::sema::{
    Compiler, Diagnostic, PreludeType, Result, ScopeId, Span, Sym, TypeId, Value, err, err_help,
    scope,
};

/// What a name declared by an `#asm` register declaration is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsmReg {
    /// General-purpose register: a 64-bit local.
    Gpr,
    /// Vector register: a 64-byte local (zmm-sized; xmm/ymm use its low bytes).
    Vec,
    /// MMX register (`str`): an 8-byte value in a 64-byte local.
    Mmx,
    /// AVX-512 op-mask register (`omr`, k0-k7): a 64-bit local.
    Mask,
}

/// The register classes a declaration may name (`x: gpr;`).
pub(crate) const REG_CLASSES: &[(&str, AsmReg)] = &[
    ("gpr", AsmReg::Gpr),
    ("vec", AsmReg::Vec),
    ("str", AsmReg::Mmx),
    ("omr", AsmReg::Mask),
    ("kmask", AsmReg::Mask),
];

impl AsmReg {
    pub(super) fn bank(self) -> Bank {
        match self {
            AsmReg::Gpr => Bank::Gpr,
            AsmReg::Vec => Bank::Vec,
            AsmReg::Mmx => Bank::Mmx,
            AsmReg::Mask => Bank::Mask,
        }
    }

    /// The bytes of the local behind the register.
    fn storage(self) -> u64 {
        match self {
            AsmReg::Gpr | AsmReg::Mask => 8,
            AsmReg::Vec | AsmReg::Mmx => 64,
        }
    }

    /// The register as a block's variable.
    pub(super) fn variable(self) -> Variable {
        Variable {
            bank: self.bank(),
            bytes: match self {
                AsmReg::Vec => 64,
                _ => 8,
            },
            signed: false,
            natural: false,
            pin: None,
        }
    }
}

impl Compiler {
    /// Canonical bootstrap operand marker, retaining its distinct source type.
    pub(in crate::sema) fn register_operand_type(&mut self, span: Span) -> Result<TypeId> {
        if self.ns.preload.is_some() {
            return self.preload_type(PreludeType::Reg, span);
        }

        let id = self.scope_all_names(self.ns.root_scope)[&Sym::intern("__reg")][0];

        match self.resolve_entity(id)? {
            scope::Resolved::Const {
                value: Value::Type(ty),
                ..
            } => Ok(ty),
            _ => err(
                Code::InternalError,
                span,
                "the prelude's `__reg` is not a type",
            ),
        }
    }

    pub(in crate::sema) fn is_register_operand_type(&mut self, ty: TypeId, span: Span) -> bool {
        matches!(self.ty.types.kind(ty), crate::types::TypeKind::Distinct(_))
            && self.register_operand_type(span).ok() == Some(ty)
    }

    /// Operand markers and `Scope` have no standalone runtime storage or procedure ABI.
    pub(in crate::sema) fn ensure_storage_type(&mut self, ty: TypeId, span: Span) -> Result<()> {
        if self.is_register_operand_type(ty, span) {
            return err_help(
                Code::AsmSimdRegisterOperand,
                span,
                "a register operand cannot be stored or passed at run time",
                "declare it inside `#asm` (`v: vec;`), or take it as a parameter of an `#expand` procedure",
            );
        }

        match self.ty.types.kind(ty).clone() {
            crate::types::TypeKind::Scope => crate::sema::lower::scope_at_runtime(span),
            crate::types::TypeKind::Array {
                elem, ..
            } => self.ensure_storage_type(elem, span),
            crate::types::TypeKind::Distinct(d) => {
                self.ensure_storage_type(self.ty.types.distincts[d.0 as usize].base, span)
            }
            _ => Ok(()),
        }
    }

    /// `x: gpr;`, `x: gpr === a;` and `x === a;` as statements.
    pub(super) fn asm_decl_item(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        decl: &AsmDecl,
    ) -> Result<()> {
        if decl.colon {
            self.asm_declare(f, scope, decl, "gpr")?;
            return Ok(());
        }

        // `x === a` pins an existing variable.
        match self.lookup_full(scope, decl.name.name)? {
            Found::Entities(ids) if !ids.is_empty() => {
                if let Some(&id) = ids.last()
                    && self.pr.asm_regs.get(&id) == Some(&AsmReg::Gpr)
                    && let EntityKind::Local {
                        addr, ..
                    } = self.entity(id).kind
                {
                    self.pr.asm_record_pin(decl, addr);
                }

                Ok(())
            }
            _ => Err(Box::new(
                Diagnostic::new(
                    Code::UnknownIdentifier,
                    decl.name.span,
                    format!("unknown identifier `{}`", decl.name.name),
                )
                .with_data(Data::Scope(scope.0)),
            )),
        }
    }

    /// Declare the register named by `decl` in the enclosing scope (reusing an earlier
    /// declaration of the same name in that scope). `default_class` applies to `name:`
    /// without a class (`vec` in a vector operand position).
    pub(super) fn asm_declare(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        decl: &AsmDecl,
        default_class: &str,
    ) -> Result<(AsmReg, Val)> {
        let class = decl.class.map_or(default_class, |c| c.name.as_str());
        let Some(&(_, kind)) = REG_CLASSES.iter().find(|(name, _)| *name == class) else {
            return err_help(
                Code::AsmUnknownRegisterClass,
                decl.class.map_or(decl.name.span, |c| c.span),
                format!("unknown `#asm` register class `{class}`"),
                "the register classes are `gpr`, `vec`, `str`, `omr` and `kmask`",
            );
        };
        let name = decl.name.name;

        if let Some(ids) = self.scope_names(scope, name)
            && let Some(&existing) = ids.last()
            && self.pr.asm_regs.get(&existing) == Some(&kind)
            && let EntityKind::Local {
                addr, ..
            } = self.entity(existing).kind
        {
            if kind == AsmReg::Gpr {
                self.pr.asm_record_pin(decl, addr);
            }

            return Ok((kind, addr));
        }

        let size = kind.storage();
        let addr = f.b.alloca(size, 8);

        f.b.zero(addr, size);

        if kind == AsmReg::Gpr {
            self.pr.asm_record_pin(decl, addr);
        }

        let depth = self.scope(scope).proc_depth;
        let ty = if matches!(kind, AsmReg::Vec | AsmReg::Mmx) {
            self.register_operand_type(decl.name.span)?
        } else {
            TypeId::U64
        };
        let id = self.add_entity(
            scope,
            name,
            decl.name.span,
            EntityKind::Local {
                ty,
                addr,
                depth,
            },
            false,
        );

        self.pr.asm_regs.insert(id, kind);
        Ok((kind, addr))
    }

    /// The register an identifier names, if it is one declared by `#asm`.
    pub(in crate::sema) fn asm_reg_named(
        &mut self,
        scope: ScopeId,
        e: &Expr,
    ) -> Result<Option<(AsmReg, Val)>> {
        if let E::Ident(name, _) = &e.kind
            && let Found::Entities(ids) = self.lookup_full(scope, *name)?
            && let Some(&id) = ids.last()
            && let Some(&kind) = self.pr.asm_regs.get(&id)
            && let EntityKind::Local {
                ty,
                addr,
                ..
            } = self.entity(id).kind
        {
            // The name is a use of the register, as it is when an expression names it.
            self.ide_note_entity_use(e.span, id, ty);
            return Ok(Some((kind, addr)));
        }

        Ok(None)
    }
}

impl ProcState {
    /// Remember that the general-purpose register at `addr` is pinned as `decl` says.
    fn asm_record_pin(&mut self, decl: &AsmDecl, addr: Val) {
        let Some(pin) = decl.pin else {
            return;
        };
        let reg = match pin {
            AsmPin::Index(i) if i < 16 => i as u8,
            AsmPin::Index(_) => return,
            AsmPin::Name(name) => {
                let name = name.name.as_str();

                match name.strip_prefix('r').unwrap_or(name) {
                    "a" | "ax" => 0,
                    "c" | "cx" => 1,
                    "d" | "dx" => 2,
                    "b" | "bx" => 3,
                    "sp" => 4,
                    "bp" => 5,
                    "si" => 6,
                    "di" => 7,
                    other => match other.parse::<u8>() {
                        Ok(n) if (8..16).contains(&n) && name.starts_with('r') => n,
                        _ => return,
                    },
                }
            }
        };

        self.asm_pins.push((reg, addr));
    }
}
