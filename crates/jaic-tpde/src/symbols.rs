//! The module's symbols: the program's functions, foreign symbols and globals, named as the
//! Cranelift backend names them, and the C library functions and file names lowering adds.
//!
//! [`Names`] names the program's symbols once for every unit. A unit's module ([`Symbols`])
//! defines its own functions and, in unit 0, the data, and declares the rest when first used, so
//! each object lists only what it refers to. Internal functions and globals another unit uses
//! ([`Plan::shared_funcs`], [`Plan::shared_globals`]) are global and hidden.
use jaic::fxhash::HashMap;
use jaic::ir::{CheckReason, FuncId, GlobalId, Linkage, LlvmIntrinsic, Program, RelocTarget};
use jaic::target::Target;
use tpde_sys::jai::{self, Module};

use super::units::Plan;
use super::{R, unsupported};

/// What a foreign symbol is to the code that uses it.
pub(crate) enum Foreign {
    Func(u32),
    Data(u32),
    /// `#intrinsic "llvm.<name>"`: lowered as the operation it names (`None`: one this backend
    /// does not lower).
    Llvm {
        name: String,
        op: Option<LlvmIntrinsic>,
    },
    /// Nothing refers to it (`Program::referenced_foreigns`), so the object does not declare it.
    Unreferenced,
}

/// A foreign symbol's name, the same in every unit.
enum ForeignName {
    /// A function (`data: false`) or variable, by its linker name, or the program's own
    /// function of that name (a `#program_export` is what the linker would bind to).
    Symbol {
        name: String,
        data: bool,
        program: Option<FuncId>,
    },
    Llvm {
        name: String,
        op: Option<LlvmIntrinsic>,
    },
    Unreferenced,
}

/// The program's symbol names and their flags without [`jai::SYM_DEFINED`], made once for all
/// units.
pub(crate) struct Names {
    funcs: Vec<Option<(String, u32)>>,
    /// Each function by its symbol name.
    by_name: HashMap<String, FuncId>,
    foreigns: Vec<ForeignName>,
    globals: Vec<(String, u32)>,
}

impl Names {
    pub(crate) fn new(program: &Program, target: Target, plan: &Plan) -> R<Names> {
        // Internal symbols that other objects reach.
        let reach = |shared: bool| {
            if shared {
                jai::SYM_GLOBAL | jai::SYM_HIDDEN
            } else {
                0
            }
        };
        let mut by_name: HashMap<String, FuncId> = HashMap::default();
        let mut funcs = Vec::with_capacity(program.funcs.len());

        for (i, func) in program.funcs.iter().enumerate() {
            let Some(func) = func else {
                funcs.push(None);
                continue;
            };

            if func.section.is_some() {
                return Err(unsupported(format!(
                    "placing procedure '{}' in a section (`@Section`) yet",
                    func.name
                )));
            }

            let (name, flags) = match &func.linkage {
                Linkage::Export(name) => (name.clone(), jai::SYM_GLOBAL),
                Linkage::Internal => (program.func_symbol(i), reach(plan.shared_funcs[i])),
            };

            funcs.push(Some((name, flags)));
        }

        for (i, func) in funcs.iter().enumerate() {
            if let Some((name, _)) = func
                && by_name.insert(name.clone(), FuncId(i as u32)).is_some()
            {
                return Err(format!("two procedures are named '{name}'").into());
            }
        }

        let referenced = program.referenced_foreigns();
        let foreigns = program
            .foreigns
            .iter()
            .zip(referenced)
            .map(|(foreign, referenced)| {
                let symbol = foreign.symbol.as_str();

                if !referenced {
                    ForeignName::Unreferenced
                } else if let Some(name) = symbol.strip_prefix("llvm.") {
                    ForeignName::Llvm {
                        name: name.to_string(),
                        op: LlvmIntrinsic::parse(symbol),
                    }
                } else {
                    // A runtime may export a function under another name
                    // (`Toolchain::renames`).
                    let name = if foreign.is_data {
                        symbol
                    } else {
                        target.toolchain().rename(symbol).unwrap_or(symbol)
                    };

                    ForeignName::Symbol {
                        name: name.to_string(),
                        data: foreign.is_data,
                        program: by_name.get(name).copied(),
                    }
                }
            })
            .collect();
        let mut globals = Vec::with_capacity(program.globals.len());

        for (i, g) in program.globals.iter().enumerate() {
            if g.section.is_some() {
                return Err(unsupported(format!(
                    "placing global '{}' in a section (`@Section`) yet",
                    g.name
                )));
            }

            globals.push(match &g.export {
                Some(name) => (name.clone(), jai::SYM_DATA | jai::SYM_GLOBAL),
                None => (
                    program.global_symbol(i),
                    jai::SYM_DATA | reach(plan.shared_globals[i]),
                ),
            });
        }

        Ok(Names {
            funcs,
            by_name,
            foreigns,
            globals,
        })
    }
}

/// An empty module.
pub(crate) fn new_module() -> Module {
    Module {
        names: Vec::new(),
        bytes: Vec::new(),
        syms: Vec::new(),
        funcs: Vec::new(),
        blocks: Vec::new(),
        succs: Vec::new(),
        insts: Vec::new(),
        refs: Vec::new(),
        vals: Vec::new(),
        cases: Vec::new(),
        data: Vec::new(),
        relocs: Vec::new(),
        arg_attrs: Vec::new(),
        check_handler: jai::NONE,
        null_fail: jai::NONE,
        reason_divide_by_zero: CheckReason::DivideByZero as u32,
        reason_bounds: CheckReason::Bounds as u32,
    }
}

fn add(m: &mut Module, name: &str, flags: u32) -> u32 {
    let start = m.names.len() as u32;

    m.names.extend_from_slice(name.as_bytes());
    m.syms.push(jai::Sym {
        name: (start, name.len() as u32),
        flags,
    });
    m.syms.len() as u32 - 1
}

/// The symbols of one unit's module, by IR id, as indices into [`Module::syms`] ([`jai::NONE`]
/// until first used).
pub(crate) struct Symbols<'n> {
    names: &'n Names,
    /// The unit of each function (`Plan::owner`), and this module's.
    owner: &'n [u32],
    unit: u32,
    funcs: Vec<u32>,
    foreigns: Vec<u32>,
    globals: Vec<u32>,
    /// The name of each source file a check reports, as a C string; made when first used.
    check_files: Vec<Option<u32>>,
    /// `jaic.null_fail(desc, address, file)`, when some function checks for null pointers.
    pub(crate) null_fail: Option<u32>,
    /// `Program::check_failed`: what a failed check calls.
    pub(crate) check_handler: Option<FuncId>,
    by_name: HashMap<String, u32>,
}

impl<'n> Symbols<'n> {
    /// The symbols of unit `unit`'s module: its own functions, in program order, then the check
    /// reporter and the null check helper when it uses them.
    pub(crate) fn declare(
        m: &mut Module,
        program: &Program,
        names: &'n Names,
        plan: &'n Plan,
        unit: u32,
    ) -> R<Symbols<'n>> {
        let mut syms = Symbols {
            names,
            owner: &plan.owner,
            unit,
            funcs: vec![jai::NONE; program.funcs.len()],
            foreigns: vec![jai::NONE; program.foreigns.len()],
            globals: vec![jai::NONE; program.globals.len()],
            check_files: vec![None; program.file_paths.len()],
            null_fail: None,
            check_handler: program.check_failed,
            by_name: HashMap::default(),
        };

        for i in 0..program.funcs.len() {
            if names.funcs[i].is_some() && plan.owner[i] == unit {
                syms.func(m, program, FuncId(i as u32))?;
            }
        }

        // Each unit that checks for null pointers has its own copy of the helper.
        syms.null_fail = program
            .funcs
            .iter()
            .zip(&plan.owner)
            .any(|(f, &owner)| owner == unit && f.as_ref().is_some_and(|f| f.null_checks))
            .then(|| add(m, "jaic.null_fail", jai::SYM_DEFINED));
        m.null_fail = syms.null_fail.unwrap_or(jai::NONE);
        m.check_handler = match program.check_failed {
            Some(id) => syms
                .func(m, program, id)
                .map_err(|_| "the check reporter has no body")?,
            None => jai::NONE,
        };

        Ok(syms)
    }

    /// The symbol of program function `id`.
    pub(crate) fn func(&mut self, m: &mut Module, program: &Program, id: FuncId) -> R<u32> {
        self.func_sym(m, id).ok_or_else(|| {
            format!(
                "'{}' is referenced but was never lowered",
                program.func_names[id.0 as usize]
            )
            .into()
        })
    }

    /// The symbol of program function `id`, if it has a body.
    fn func_sym(&mut self, m: &mut Module, id: FuncId) -> Option<u32> {
        let i = id.0 as usize;

        if self.funcs[i] == jai::NONE {
            let (name, flags) = self.names.funcs[i].as_ref()?;
            let defined = if self.owner[i] == self.unit {
                jai::SYM_DEFINED
            } else {
                0
            };

            self.funcs[i] = add(m, name, flags | defined);
        }

        Some(self.funcs[i])
    }

    /// The symbol of global `id`, defined by unit 0.
    pub(crate) fn global(&mut self, m: &mut Module, id: GlobalId) -> u32 {
        let i = id.0 as usize;

        if self.globals[i] == jai::NONE {
            let (name, flags) = &self.names.globals[i];
            let defined = if self.unit == 0 {
                jai::SYM_DEFINED
            } else {
                0
            };

            self.globals[i] = add(m, name, flags | defined);
        }

        self.globals[i]
    }

    /// What foreign symbol `id` is, declaring it when first used.
    pub(crate) fn foreign(
        &mut self,
        m: &mut Module,
        program: &Program,
        id: jaic::ir::ForeignId,
    ) -> R<Foreign> {
        let i = id.0 as usize;

        Ok(match &self.names.foreigns[i] {
            ForeignName::Llvm {
                name,
                op,
            } => Foreign::Llvm {
                name: name.clone(),
                op: *op,
            },
            ForeignName::Unreferenced => Foreign::Unreferenced,
            &ForeignName::Symbol {
                ref name,
                data,
                program: own,
            } => {
                if self.foreigns[i] == jai::NONE {
                    let flags = if data {
                        jai::SYM_DATA
                    } else {
                        0
                    };

                    self.foreigns[i] = if let Some(f) = own {
                        self.func(m, program, f)?
                    } else {
                        self.external(m, name, flags)
                    };
                }

                if data {
                    Foreign::Data(self.foreigns[i])
                } else {
                    Foreign::Func(self.foreigns[i])
                }
            }
        })
    }

    /// The external symbol `name`, declared once per module.
    fn external(&mut self, m: &mut Module, name: &str, flags: u32) -> u32 {
        if let Some(&sym) = self.by_name.get(name) {
            return sym;
        }

        let sym = add(m, name, flags);

        self.by_name.insert(name.to_string(), sym);
        sym
    }

    /// The `llvm.*` operation foreign symbol `id` names, if it is one.
    pub(crate) fn llvm_op(&self, id: jaic::ir::ForeignId) -> Option<LlvmIntrinsic> {
        match &self.names.foreigns[id.0 as usize] {
            ForeignName::Llvm {
                op, ..
            } => *op,
            _ => None,
        }
    }

    /// A C library function (`memcpy`, `sin`...), declared when first used, or the program's
    /// own function of that name.
    pub(crate) fn helper(&mut self, m: &mut Module, name: &str) -> u32 {
        match self.names.by_name.get(name) {
            Some(&f) if let Some(sym) = self.func_sym(m, f) => sym,
            _ => self.external(m, name, 0),
        }
    }

    /// The function `name`, defined in the object by its machine code
    /// (`jaic_native::machine_code`).
    pub(crate) fn machine_code(&mut self, m: &mut Module, name: &str, code: &[u8]) -> u32 {
        if let Some(&sym) = self.by_name.get(name) {
            return sym;
        }

        let sym = add(m, name, jai::SYM_DEFINED);
        let start = m.bytes.len() as u32;

        m.bytes.extend_from_slice(code);
        m.data.push(jai::Data {
            bytes: Some((start, code.len() as u32)),
            size: code.len() as u64,
            sym,
            align: 16,
            first_reloc: m.relocs.len() as u32,
            nrelocs: 0,
            read_only: true,
            code: true,
        });
        self.by_name.insert(name.to_string(), sym);
        sym
    }

    /// The name of source file `file` as a C string, for a failed check's report.
    pub(crate) fn check_file(&mut self, m: &mut Module, file: u32) -> R<u32> {
        let slot = self
            .check_files
            .get_mut(file as usize)
            .ok_or("a check in a source file with no name")?;

        Ok(*slot.get_or_insert_with(|| {
            add(
                m,
                &format!("jaic.file.{file}"),
                jai::SYM_DATA | jai::SYM_DEFINED,
            )
        }))
    }

    /// Give every global (in unit 0) and source file name its contents.
    pub(crate) fn define_data(&mut self, m: &mut Module, program: &Program) -> R<()> {
        let globals = if self.unit == 0 {
            &program.globals[..]
        } else {
            &[]
        };

        for (i, g) in globals.iter().enumerate() {
            let size = g.size.max(g.init.len() as u64).max(1);
            let first_reloc = m.relocs.len() as u32;

            for reloc in &g.relocs {
                let sym = match reloc.target {
                    RelocTarget::Global(id) => self.global(m, id),
                    RelocTarget::Func(id) => self.func(m, program, id)?,
                    RelocTarget::Foreign(id) => match self.foreign(m, program, id)? {
                        Foreign::Func(sym) | Foreign::Data(sym) => sym,
                        Foreign::Llvm {
                            name, ..
                        } => {
                            return Err(unsupported(format!(
                                "the address of the intrinsic `llvm.{name}`"
                            )));
                        }
                        Foreign::Unreferenced => {
                            return Err(format!(
                                "'{}' is referenced but was not declared",
                                program.foreigns[id.0 as usize].symbol
                            )
                            .into());
                        }
                    },
                };

                m.relocs.push(jai::Reloc {
                    offset: reloc.offset,
                    addend: reloc.addend,
                    sym,
                    pad: 0,
                });
            }

            let bytes = if g.init.iter().any(|&b| b != 0) {
                let start = m.bytes.len() as u32;

                m.bytes.extend_from_slice(&g.init);
                m.bytes.resize(start as usize + size as usize, 0);
                Some((start, size as u32))
            } else {
                None
            };

            let sym = self.global(m, GlobalId(i as u32));

            m.data.push(jai::Data {
                bytes,
                size,
                sym,
                align: u32::try_from(g.align.max(1)).unwrap_or(u32::MAX),
                first_reloc,
                nrelocs: m.relocs.len() as u32 - first_reloc,
                read_only: g.read_only,
                code: false,
            });
        }

        for (file, sym) in self.check_files.iter().enumerate() {
            let Some(sym) = *sym else {
                continue;
            };
            let path = program
                .file_paths
                .get(file)
                .map(|p| jaic::display_path(std::path::Path::new(p)))
                .unwrap_or_default();
            let start = m.bytes.len() as u32;

            m.bytes.extend_from_slice(path.as_bytes());
            m.bytes.push(0);
            m.data.push(jai::Data {
                bytes: Some((start, path.len() as u32 + 1)),
                size: path.len() as u64 + 1,
                sym,
                align: 1,
                first_reloc: m.relocs.len() as u32,
                nrelocs: 0,
                read_only: true,
                code: false,
            });
        }

        Ok(())
    }
}
