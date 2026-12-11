//! The module's symbols: the program's functions, foreign symbols and globals, named as the
//! Cranelift backend names them, and the C library functions and file names lowering adds.
use jaic::fxhash::HashMap;
use jaic::ir::{CheckReason, FuncId, Linkage, Program, RelocTarget};
use jaic::target::Target;
use tpde_sys::jai::{self, Module};

use super::{R, unsupported};

/// What a foreign symbol is to the code that uses it.
pub(crate) enum Foreign {
    Func(u32),
    Data(u32),
    /// `#intrinsic "llvm.<name>"`: lowered as the operation it names.
    Llvm(String),
    /// Nothing refers to it (`Program::referenced_foreigns`), so the object does not declare it.
    Unreferenced,
}

/// Every symbol of the program, by IR id, as indices into [`Module::syms`].
pub(crate) struct Symbols {
    pub(crate) funcs: Vec<Option<u32>>,
    pub(crate) foreigns: Vec<Foreign>,
    pub(crate) globals: Vec<u32>,
    /// The name of each source file a check reports, as a C string; made when first used.
    check_files: Vec<Option<u32>>,
    /// `jaic.null_fail(desc, address, file)`, when some function checks for null pointers.
    pub(crate) null_fail: Option<u32>,
    /// `Program::check_failed`: what a failed check calls.
    pub(crate) check_handler: Option<FuncId>,
    by_name: HashMap<String, u32>,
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

impl Symbols {
    pub(crate) fn declare(m: &mut Module, program: &Program, target: Target) -> R<Symbols> {
        let mut by_name: HashMap<String, u32> = HashMap::default();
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
                Linkage::Export(name) => (name.clone(), jai::SYM_DEFINED | jai::SYM_GLOBAL),
                Linkage::Internal => (format!("{}.{i}", func.name), jai::SYM_DEFINED),
            };

            if by_name.contains_key(&name) {
                return Err(format!("two procedures are named '{name}'").into());
            }

            let sym = add(m, &name, flags);

            by_name.insert(name, sym);
            funcs.push(Some(sym));
        }

        let referenced = program.referenced_foreigns();
        let mut foreigns = Vec::with_capacity(program.foreigns.len());

        for (foreign, referenced) in program.foreigns.iter().zip(referenced) {
            let symbol = foreign.symbol.as_str();

            foreigns.push(if !referenced {
                Foreign::Unreferenced
            } else if let Some(name) = symbol.strip_prefix("llvm.") {
                Foreign::Llvm(name.to_string())
            } else {
                // A runtime may export a function under another name (`Toolchain::renames`),
                // and a `#program_export` of the same name is what the linker would bind to.
                let name = if foreign.is_data {
                    symbol
                } else {
                    target.toolchain().rename(symbol).unwrap_or(symbol)
                };
                let sym = if let Some(&sym) = by_name.get(name) {
                    sym
                } else {
                    let flags = if foreign.is_data {
                        jai::SYM_DATA
                    } else {
                        0
                    };
                    let sym = add(m, name, flags);

                    by_name.insert(name.to_string(), sym);
                    sym
                };

                if foreign.is_data {
                    Foreign::Data(sym)
                } else {
                    Foreign::Func(sym)
                }
            });
        }

        let mut globals = Vec::with_capacity(program.globals.len());

        for (i, g) in program.globals.iter().enumerate() {
            if g.section.is_some() {
                return Err(unsupported(format!(
                    "placing global '{}' in a section (`@Section`) yet",
                    g.name
                )));
            }

            let (name, flags) = match &g.export {
                Some(name) => (
                    name.clone(),
                    jai::SYM_DATA | jai::SYM_DEFINED | jai::SYM_GLOBAL,
                ),
                None => (format!("{}.g{i}", g.name), jai::SYM_DATA | jai::SYM_DEFINED),
            };

            globals.push(add(m, &name, flags));
        }

        let null_fail = program
            .funcs
            .iter()
            .flatten()
            .any(|f| f.null_checks)
            .then(|| add(m, "jaic.null_fail", jai::SYM_DEFINED));
        let check_handler = program.check_failed;

        m.null_fail = null_fail.unwrap_or(jai::NONE);
        m.check_handler = match check_handler {
            Some(id) => funcs[id.0 as usize].ok_or("the check reporter has no body")?,
            None => jai::NONE,
        };

        Ok(Symbols {
            funcs,
            foreigns,
            globals,
            check_files: vec![None; program.file_paths.len()],
            null_fail,
            check_handler,
            by_name,
        })
    }

    /// A C library function (`memcpy`, `sin`...), declared when first used.
    pub(crate) fn helper(&mut self, m: &mut Module, name: &str) -> u32 {
        if let Some(&sym) = self.by_name.get(name) {
            return sym;
        }

        let sym = add(m, name, 0);

        self.by_name.insert(name.to_string(), sym);
        sym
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

    /// The symbol of program function `id`.
    pub(crate) fn func(&self, program: &Program, id: FuncId) -> R<u32> {
        self.funcs[id.0 as usize].ok_or_else(|| {
            format!(
                "'{}' is referenced but was never lowered",
                program.func_names[id.0 as usize]
            )
            .into()
        })
    }

    /// Give every global and source file name its contents.
    pub(crate) fn define_data(&self, m: &mut Module, program: &Program) -> R<()> {
        for (i, g) in program.globals.iter().enumerate() {
            let size = g.size.max(g.init.len() as u64).max(1);
            let first_reloc = m.relocs.len() as u32;

            for reloc in &g.relocs {
                let sym = match reloc.target {
                    RelocTarget::Global(id) => self.globals[id.0 as usize],
                    RelocTarget::Func(id) => self.func(program, id)?,
                    RelocTarget::Foreign(id) => match &self.foreigns[id.0 as usize] {
                        Foreign::Func(sym) | Foreign::Data(sym) => *sym,
                        Foreign::Llvm(name) => {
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

            m.data.push(jai::Data {
                bytes,
                size,
                sym: self.globals[i],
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
