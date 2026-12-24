//! Which code the entry points reach, and dropping the rest before output is written.

use std::sync::Arc;

use super::driver::ProgramMark;
use super::{Output, ir};
use crate::ir::asm;

/// The functions, globals and foreign symbols the entry points reach, by index.
pub(super) struct Reachable {
    pub(super) funcs: Vec<bool>,
    pub(super) globals: Vec<bool>,
    foreigns: Vec<bool>,
}

impl Output {
    /// Before writing output: the program is what its entry points reach. An exported function
    /// (`main` is one) or global, and the check reporter, start the walk; a function nothing from
    /// there calls or takes the address of (compile-time code, a procedure only a `#run` uses) is
    /// dropped, a global nothing reaches is emptied (no bytes, no pointers), and a foreign symbol only dropped code used no longer pulls in its library.
    /// Compile-time code may have written a global since (`#no_reset`), so a global's relocations
    /// are followed as they stand. Assembly for the whole module can name any symbol, so a program
    /// with some keeps everything lowered before `check_unreferenced`. The runtime information
    /// describes every global, which is no use of one.
    pub(super) fn reachable_code(&mut self) -> Option<Reachable> {
        let mark = self.unreferenced_from.take()?;

        Some(self.reachable_from(&mark, self.program.funcs.len()))
    }

    /// The `#asm` blocks the program holds, walking from its entry points; code only compile time
    /// runs is not part of it. With `checked`, also from the declarations nothing uses, which
    /// were lowered only to be checked.
    pub(super) fn asm_blocks_in_program(&self, checked: bool) -> Vec<Arc<asm::AsmBlock>> {
        // Without a mark nothing was lowered for checking alone.
        let mark = self.unreferenced_from.unwrap_or(ProgramMark {
            funcs: 0,
            globals: 0,
            foreigns: 0,
        });
        let unused = if checked {
            mark.funcs
        } else {
            self.program.funcs.len()
        };
        let live = self.reachable_from(&mark, unused).funcs;

        self.program
            .funcs
            .iter()
            .zip(live)
            .filter_map(|(f, live)| f.as_ref().filter(|_| live))
            .flat_map(|f| &f.blocks)
            .flat_map(|b| &b.insts)
            .filter_map(|inst| match inst {
                ir::Inst::Asm(asm) => Some(asm.block.clone()),
                _ => None,
            })
            .collect()
    }

    /// The walk from the exports and from every function at or past `roots_from`.
    fn reachable_from(&self, mark: &ProgramMark, roots_from: usize) -> Reachable {
        let program = &self.program;
        let described = self.described_data.map(|d| d.records.0 as usize);
        let keep_older = !program.module_asm.is_empty();
        let mut funcs: Vec<bool> = (0..program.funcs.len())
            .map(|i| keep_older && i < mark.funcs)
            .collect();
        let mut globals: Vec<bool> = (0..program.globals.len())
            .map(|i| keep_older && i < mark.globals)
            .collect();
        let mut foreigns: Vec<bool> = (0..program.foreigns.len())
            .map(|i| i < mark.foreigns)
            .collect();

        for (i, f) in program.funcs.iter().enumerate() {
            if i >= roots_from
                || f.as_ref()
                    .is_some_and(|f| matches!(f.linkage, ir::Linkage::Export(_)))
            {
                funcs[i] = true;
            }
        }

        for (i, g) in program.globals.iter().enumerate() {
            globals[i] |= g.export.is_some() || g.section.is_some();
        }

        // Native code calls the check reporter from its failure paths, not through an `Inst`.
        if let Some(handler) = program.check_failed {
            funcs[handler.0 as usize] = true;
        }

        let mut func_work: Vec<usize> = (0..funcs.len()).filter(|&i| funcs[i]).collect();
        let mut global_work: Vec<usize> = (0..globals.len()).filter(|&i| globals[i]).collect();
        let mark_live = |live: &mut Vec<bool>, work: &mut Vec<usize>, i: usize| {
            if !live[i] {
                live[i] = true;
                work.push(i);
            }
        };

        while !func_work.is_empty() || !global_work.is_empty() {
            while let Some(g) = global_work.pop() {
                if described == Some(g) {
                    continue;
                }

                for r in &program.globals[g].relocs {
                    match r.target {
                        ir::RelocTarget::Func(f) => {
                            mark_live(&mut funcs, &mut func_work, f.0 as usize);
                        }
                        ir::RelocTarget::Global(h) => {
                            mark_live(&mut globals, &mut global_work, h.0 as usize);
                        }
                        ir::RelocTarget::Foreign(x) => foreigns[x.0 as usize] = true,
                    }
                }
            }

            while let Some(f) = func_work.pop() {
                let Some(func) = &program.funcs[f] else {
                    continue;
                };

                for inst in func.blocks.iter().flat_map(|b| &b.insts) {
                    match inst {
                        ir::Inst::Call(call) => match call.callee {
                            ir::Callee::Func(g) => {
                                mark_live(&mut funcs, &mut func_work, g.0 as usize);
                            }
                            ir::Callee::Foreign(x) => foreigns[x.0 as usize] = true,
                            ir::Callee::Indirect(..) => {}
                        },
                        ir::Inst::FuncAddr {
                            func, ..
                        } => mark_live(&mut funcs, &mut func_work, func.0 as usize),
                        ir::Inst::GlobalAddr {
                            global, ..
                        } => mark_live(&mut globals, &mut global_work, global.0 as usize),
                        ir::Inst::ForeignAddr {
                            foreign, ..
                        } => foreigns[foreign.0 as usize] = true,
                        _ => {}
                    }
                }
            }
        }

        Reachable {
            funcs,
            globals,
            foreigns,
        }
    }

    /// Drops what `reachable_code` found nothing reaches, and what was made since (the code a
    /// `#modify` ran while debug types were described is compile-time code).
    pub(super) fn drop_unreferenced_code(&mut self, reachable: Option<Reachable>) {
        let Some(Reachable {
            mut funcs,
            mut globals,
            mut foreigns,
        }) = reachable
        else {
            return;
        };
        let program = &mut self.program;

        funcs.resize(program.funcs.len(), false);
        globals.resize(program.globals.len(), false);
        foreigns.resize(program.foreigns.len(), false);

        for (f, live) in program.funcs.iter_mut().zip(funcs) {
            if !live {
                *f = None;
            }
        }

        program.release_dead_global_keys(&globals);

        for (g, live) in program.globals.iter_mut().zip(&globals) {
            if !live {
                g.init = Vec::new();
                g.relocs = Vec::new();
                g.size = 0;
            }
        }

        program.name_emptied_globals(&globals);

        let described: crate::fxhash::HashSet<u32> =
            program.debug_globals.iter().map(|g| g.global.0).collect();

        program.omitted_globals = (globals.iter().enumerate())
            .filter(|&(i, &live)| !live && !described.contains(&(i as u32)))
            .map(|(i, _)| i as u32)
            .collect();

        for (x, live) in program.foreigns.iter_mut().zip(foreigns) {
            if !live {
                x.library = None;
            }
        }
    }
}
