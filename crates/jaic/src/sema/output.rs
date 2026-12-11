//! What this compile produces: the IR program, the constant data pooled into its globals, and
//! the output compile-time code printed.
use std::sync::Arc;

use super::body_probe::{Probed, W};
use crate::fxhash::HashMap;
use crate::ir;
use crate::sema::{PackKey, driver, runtime_config};
use crate::types::TypeId;

/// A constant's type, bytes and relocations: what a constant global is interned by.
pub(super) type ConstAddrKey = (TypeId, Vec<u8>, Vec<ir::Reloc>);

#[derive(Default)]

/// What the compile produces.
pub struct Output {
    /// The IR program being built.
    pub program: Probed<ir::Program, { W::OutProgram as usize }>,
    pub(in crate::sema) registered_data_segments:
        Probed<HashMap<ir::GlobalId, u16>, { W::OutRegisteredDataSegments as usize }>,
    /// `__runtime_info`, when the program references it.
    pub(in crate::sema) runtime_info: Option<ir::GlobalId>,
    pub(in crate::sema) runtime_storage_global: Option<ir::GlobalId>,
    pub(in crate::sema) runtime_storage_dependencies: runtime_config::RuntimeStorageDependencies,
    /// String literal globals, deduplicated.
    pub strings: Probed<HashMap<Arc<[u8]>, ir::GlobalId>, { W::OutStrings as usize }>,
    /// Static storage for aggregate constants whose address was taken, one per distinct image.
    pub const_addr_globals:
        Probed<HashMap<ConstAddrKey, ir::GlobalId>, { W::OutConstAddrGlobals as usize }>,
    /// The data of constant views made from baked variadic arguments, deduplicated by
    /// contents so that equal argument lists share one global (and one instance).
    pub packs: Probed<HashMap<PackKey, ir::GlobalId>, { W::OutPacks as usize }>,
    /// What compile-time code printed.
    pub output: Probed<Vec<u8>, { W::OutOutput as usize }>,
    /// Spin lock word shared by `lock_cmpxchg8b`/`lock_cmpxchg16b` in `#asm` blocks.
    pub asm_pair_lock: Option<ir::GlobalId>,
    /// The AES S-boxes used by `aesenc` & co. in `#asm` blocks.
    pub asm_aes_tables: Option<ir::GlobalId>,
    /// The declaration of each global variable of a host twin, so a pointer to one that a run
    /// returns can be matched with the target's own (`host_import`). Empty elsewhere.
    pub(in crate::sema) declared_globals:
        HashMap<ir::GlobalId, (crate::intern::Sym, crate::source::Span)>,
    /// `#no_reset` globals with their types: compiled output starts from the values that
    /// compile-time code left in them (`prepare_compiled_output`).
    pub no_reset_globals: Probed<Vec<(ir::GlobalId, TypeId)>, { W::OutNoResetGlobals as usize }>,
    /// How much code existed when `finish_program` began checking what the program does not
    /// reach: compiled output drops what was made after it and is still unreferenced.
    pub(in crate::sema) unreferenced_from: Option<driver::ProgramMark>,
}

impl Output {
    /// A read-only global holding the image of an aggregate constant.
    pub fn const_global(
        &mut self,
        size: u64,
        align: u64,
        agg: &super::value::Aggregate,
    ) -> ir::GlobalId {
        if let Some(g) = crate::sema::speculative::local_const(size, align, agg) {
            return g;
        }

        let name = format!("const.{}", self.program.globals.len());

        self.program.add_global(ir::Global {
            name,
            size,
            align,
            init: agg.bytes.clone(),
            relocs: agg.relocs.clone(),
            read_only: true,
            export: None,
            section: None,
        })
    }

    /// Read-only global holding the text of the note at `place`. Not shared with equal strings,
    /// so reads of its bytes are reads of that one note.
    pub fn note_global(
        &mut self,
        bytes: &[u8],
        place: crate::interp::note_watch::NotePlace,
    ) -> ir::GlobalId {
        let mut init = bytes.to_vec();

        init.push(0);
        let name = format!("note.{}", self.program.note_globals.len());
        let g = self.program.add_global(ir::Global {
            name,
            size: init.len() as u64,
            align: 1,
            init,
            relocs: Vec::new(),
            read_only: true,
            export: None,
            section: None,
        });

        self.program.note_globals.insert(g, place);
        g
    }

    /// Read-only global holding the bytes of a string literal.
    pub fn string_global(&mut self, bytes: &Arc<[u8]>) -> ir::GlobalId {
        let found = self.strings.get(bytes).copied();

        super::body_probe::lookup(super::body_probe::Lookup::Strings, found.is_some());

        if let Some(g) = found {
            return g;
        }

        // A speculative body asks for the global when it is committed.
        if let Some(g) = crate::sema::speculative::local_string(bytes) {
            return g;
        }

        let mut init = bytes.to_vec();

        init.push(0); // keep literals C-compatible
        let g = self.program.add_global(ir::Global {
            name: format!("str.{}", self.strings.len()),
            size: init.len() as u64,
            align: 1,
            init,
            relocs: Vec::new(),
            read_only: true,
            export: None,
            section: None,
        });

        self.strings.insert(bytes.clone(), g);
        g
    }

    /// An empty program built for another platform than this compiler's when `cross_target`.
    pub(in crate::sema) fn new(
        cross_target: bool,
        os: crate::target::TargetOs,
        cpu: crate::target::TargetCpu,
    ) -> Self {
        let mut out = Self::default();

        out.program.cross_target = cross_target;
        out.program.target_os = Some(os);
        out.program.target_cpu = Some(cpu);
        out
    }

    /// Drop what only running or emitting the program needs: the bodies of every procedure
    /// lowered so far (keeping their signatures) and the globals' initial contents (keeping
    /// their ids, sizes and names).
    pub(in crate::sema) fn release_lowered(&mut self) {
        for func in self.program.funcs.iter_mut().flatten() {
            func.blocks = Vec::new();
            func.vals = Vec::new();
            func.slots = Vec::new();
            func.trusted = Vec::new();
            func.debug = None;
        }

        for global in &mut self.program.globals {
            global.init = Vec::new();
            global.relocs = Vec::new();
        }

        self.program.debug_types = HashMap::default();
        self.program.debug_globals = Vec::new();
    }
}
