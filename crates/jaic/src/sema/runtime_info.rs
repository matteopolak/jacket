//! `__runtime_info`: the compiler-provided `Runtime_Info` behind the Compiler
//! module's `get_runtime_info()` (type table and global data segments, used
//! e.g. by the memory debugger to scan globals for live pointers).
//!
//! The global is created on first reference and filled by `finish_program`
//! once every global and type descriptor of the program exists. Layouts follow
//! `stdlib/Compiler/workspace.jai`: `Runtime_Info { type_table: [] *Type_Info;
//! global_data_info: *Global_Data_Info; }`, `Global_Data_Info { version_stamp:
//! u64; segment_info: [] Global_Data_Segment_Info; }`,
//! `Global_Data_Segment_Info { segment_tag: u16; data: [] u8; }`.
use scope::{EntityKind, Resolved, ScopeKind};

use super::{
    Arc, Compiler, Diagnostic, EntityId, HashSet, Result, Span, TypeId, Value, ast, ir, scope,
};
use crate::diagnostics::Code;
use crate::layout::{DataLayout, Member, Packed};
use crate::sema::Output;
use crate::sema::TypeState;
use crate::types::{LayoutState, TypeKind};

const SEGMENT_DATA: u16 = 1;
const SEGMENT_RDATA: u16 = 2;

/// `Runtime_Info { type_table: [] *Type_Info; global_data_info: *Global_Data_Info; }`.
fn runtime_info_layout(layout: &DataLayout) -> Packed {
    layout.pack(&[Member::View, Member::Ptr])
}

/// `Global_Data_Info { version_stamp: u64; segment_info: [] Global_Data_Segment_Info; }`.
fn global_data_info_layout(layout: &DataLayout) -> Packed {
    layout.pack(&[Member::Int(8), Member::View])
}

/// `Global_Data_Segment_Info { segment_tag: u16; data: [] u8; }`.
fn segment_info_layout(layout: &DataLayout) -> Packed {
    layout.pack(&[Member::Int(2), Member::View])
}

/// The library-less `#foreign` global the compiler defines with the program's segments.
pub(super) const RUNTIME_INFO: &str = "__runtime_info";

impl Compiler {
    pub(super) fn runtime_info_global(&mut self, _span: Span) -> Result<ir::GlobalId> {
        if let Some(g) = self.out.runtime_info {
            return Ok(g);
        }

        let size = runtime_info_layout(&self.options.layout()).size;
        let g = self
            .out
            .data_global(RUNTIME_INFO, size, Vec::new(), Vec::new());

        self.out.runtime_info = Some(g);
        Ok(g)
    }

    /// `__jaic_build_directory: string #elsewhere;` in `Runtime_Support`: the directory the
    /// build started in (`crate::display_base`) with a trailing separator, or empty. Native
    /// failure reports strip it from source paths, so they read like the interpreter's.
    pub(super) fn build_directory_global(&mut self) -> ir::GlobalId {
        let mut text = crate::display_base()
            .map(|dir| dir.display().to_string())
            .unwrap_or_default();

        if !text.is_empty() && !text.ends_with(std::path::MAIN_SEPARATOR) {
            text.push(std::path::MAIN_SEPARATOR);
        }

        let bytes: Arc<[u8]> = Arc::from(text.as_bytes());
        let data = self.out.string_global(&bytes);
        let view = self.ty.types.builtins().view;
        let mut init = vec![0; view.size as usize];

        self.options
            .layout
            .write_view(&mut init, text.len() as u64, 0);
        let reloc = ir::Reloc {
            offset: view.data,
            target: ir::RelocTarget::Global(data),
            addend: 0,
        };

        self.out.data_global(
            super::private_names::BUILD_DIRECTORY,
            view.size,
            init,
            vec![reloc],
        )
    }

    /// Fill `__runtime_info` (if the program uses it) from the final program.
    pub(super) fn fill_runtime_info(&mut self) -> Result<()> {
        let Some(info) = self.out.runtime_info else {
            return Ok(());
        };
        let reloc = |offset: u64, target: ir::GlobalId| ir::Reloc {
            offset,
            target: ir::RelocTarget::Global(target),
            addend: 0,
        };
        let data_globals: Vec<(ir::GlobalId, u64, bool)> = self
            .out
            .program
            .globals
            .iter()
            .enumerate()
            .filter(|(_, g)| g.size > 0)
            .map(|(i, g)| (ir::GlobalId(i as u32), g.size, g.read_only))
            .collect();

        let mut types: Vec<(TypeId, ir::GlobalId)> = self
            .ty
            .infos
            .iter()
            .filter(|(t, _)| !self.ty.snapshot_infos.contains(t))
            .map(|(&t, &g)| (t, g))
            .collect();

        types.sort_by_key(|&(t, _)| t);
        let layout = self.options.layout();
        let pointer = layout.ptr_bytes();
        let table_relocs = (0..types.len())
            .map(|i| reloc(i as u64 * pointer, types[i].1))
            .collect();
        let table = self.out.data_global(
            "__runtime_info.type_table",
            types.len() as u64 * pointer,
            vec![0; types.len() * pointer as usize],
            table_relocs,
        );

        let view = layout.builtins().view;
        let segment = segment_info_layout(&layout);
        let mut segments = vec![0u8; data_globals.len() * segment.size as usize];
        let mut segment_relocs = Vec::new();

        for (i, &(global, size, read_only)) in data_globals.iter().enumerate() {
            let at = i * segment.size as usize;
            let tag = self
                .out
                .registered_data_segments
                .get(&global)
                .copied()
                .unwrap_or(if read_only {
                    SEGMENT_RDATA
                } else {
                    SEGMENT_DATA
                });
            let view_at = at + segment.offsets[1] as usize;

            layout.write_u16(&mut segments[at + segment.offsets[0] as usize..], tag);
            layout.write_view(&mut segments[view_at..], size, 0);
            segment_relocs.push(reloc(view_at as u64 + view.data, global));
        }

        let segments = self.out.data_global(
            "__runtime_info.segments",
            segments.len() as u64,
            segments,
            segment_relocs,
        );

        let data_info = global_data_info_layout(&layout);
        let mut gdi = vec![0u8; data_info.size as usize];
        let segment_view = data_info.offsets[1];

        layout.write_view(
            &mut gdi[segment_view as usize..],
            data_globals.len() as u64,
            0,
        );
        let gdi = self.out.data_global(
            "__runtime_info.global_data_info",
            data_info.size,
            gdi,
            vec![reloc(segment_view + view.data, segments)],
        );

        let record = runtime_info_layout(&layout);
        let mut bytes = vec![0u8; record.size as usize];

        layout.write_view(&mut bytes, types.len() as u64, 0);
        let g = &mut self.out.program.globals[info.0 as usize];

        g.init = bytes;
        g.relocs = vec![reloc(view.data, table), reloc(record.offsets[1], gdi)];
        self.ct
            .interp
            .refresh_global(&self.out.program, info)
            .map_err(|t| {
                Box::new(Diagnostic::new(
                    Code::RuntimeTrap,
                    Span::NONE,
                    t.into_message(),
                ))
            })
    }

    /// Whether the compile-time function `root` can reach the `get_type_table` primitive
    /// through direct calls (bodies not lowered yet count as not reaching).
    pub(super) fn reaches_type_table(&self, root: ir::FuncId) -> bool {
        if self.ty.table_funcs.is_empty() {
            return false;
        }

        let mut seen = HashSet::default();
        let mut work = vec![root];

        while let Some(f) = work.pop() {
            if self.ty.table_funcs.contains(&f) {
                return true;
            }

            if !seen.insert(f) {
                continue;
            }

            let Some(Some(func)) = self.out.program.funcs.get(f.0 as usize) else {
                continue;
            };

            for inst in func.blocks.iter().flat_map(|b| &b.insts) {
                if let ir::Inst::Call(call) = inst
                    && let ir::Callee::Func(callee) = call.callee
                {
                    work.push(callee);
                }
            }
        }

        false
    }

    /// Build the table `get_type_table()` returns to compile-time code: a descriptor for every
    /// type declared or used so far, used or not. Declared structs and enums are resolved
    /// here (a declaration that cannot be yet is left out and tried again at the next
    /// snapshot), and the result is the descriptor addresses in memory the interpreter keeps
    /// for as long as it lives. Cheap when nothing changed since the last call.
    pub fn refresh_type_table(&mut self) {
        // Describing a type can run compile-time code, which asks again: the pass underway
        // covers every type, and ending a second one would clear `in_snapshot` under it.
        if self.ty.in_snapshot {
            return;
        }

        let key = (
            self.ns.entities.len(),
            self.ty.types.count(),
            self.ty.infos.len(),
        );

        if key == self.ty.snapshot_key {
            return;
        }

        crate::stats::TYPE_TABLE_PASSES.bump();
        let span = Span::NONE;

        self.resolve_declared_types();
        let before: HashSet<TypeId> = self.ty.infos.keys().copied().collect();

        self.ty.in_snapshot = true;
        let mut index = 0;

        while index < self.ty.types.count() {
            let ty = TypeId(index as u32);

            index += 1;

            if !self.ty.describable_now(ty) {
                continue;
            }

            // A descriptor that cannot be built yet is left out.
            let _ = self.type_info_global(ty, span);
        }

        self.ty.in_snapshot = false;

        for &ty in self.ty.infos.keys() {
            if !before.contains(&ty) {
                self.ty.snapshot_infos.insert(ty);
            }
        }

        let mut entries: Vec<(TypeId, ir::GlobalId)> =
            self.ty.infos.iter().map(|(&t, &g)| (t, g)).collect();

        entries.sort_by_key(|&(t, _)| t);
        let mut table = Vec::with_capacity(entries.len());

        for (_, g) in entries {
            if let Ok(addr) = self.ct.interp.global_addr(&self.out.program, g) {
                table.push(addr);
            }
        }

        let count = table.len() as u64;

        // A table that cannot be made is empty, as one with no types is.
        self.ct.interp.ct_type_table = match self.ct.interp.keep_pointers(&table) {
            Some(address) => (address, count),
            None => (0, 0),
        };
        self.ty.snapshot_key = (
            self.ns.entities.len(),
            self.ty.types.count(),
            self.ty.infos.len(),
        );
    }

    /// Resolve the plain structs and enums declared at file, module and root level, so their
    /// types exist even when nothing named them yet.
    fn resolve_declared_types(&mut self) {
        let mut index = 0;

        while index < self.ns.entities.len() {
            let id = EntityId(index as u32);

            index += 1;
            let e = self.entity(id);

            if !matches!(
                self.scope(e.scope).kind,
                ScopeKind::Module | ScopeKind::File | ScopeKind::Root
            ) {
                continue;
            }

            let EntityKind::Decl {
                decl, ..
            } = &e.kind
            else {
                continue;
            };
            let plain = decl.kind == ast::DeclKind::Const
                && match decl.value.get().map(|v| &v.kind) {
                    Some(ast::ExprKind::Struct(lit)) => lit.params.is_empty(),
                    Some(ast::ExprKind::Enum(_)) => true,
                    _ => false,
                };

            if !plain {
                continue;
            }

            let span = e.span;

            if let Ok(Resolved::Const {
                value: Value::Type(t),
                ..
            }) = self.resolve_entity(id)
                && let TypeKind::Struct(s) = self.ty.types.kind(t).clone()
            {
                let _ = self.layout_struct(s, span);
            }
        }
    }
}

impl TypeState {
    /// A type the table can describe without resolving anything further: not a template or
    /// compile-time-only entity, and a struct only once it is laid out.
    fn describable_now(&self, ty: TypeId) -> bool {
        match self.types.kind(ty) {
            TypeKind::Struct(s) => self.types.struct_info(*s).layout == LayoutState::Done,
            TypeKind::Null
            | TypeKind::CompileTimeOnly
            | TypeKind::PolyParam
            | TypeKind::PolyStruct {
                ..
            }
            | TypeKind::Type
            | TypeKind::Any
            | TypeKind::Code
            | TypeKind::Scope => false,
            _ => true,
        }
    }
}

impl Output {
    fn data_global(
        &mut self,
        name: &str,
        size: u64,
        init: Vec<u8>,
        relocs: Vec<ir::Reloc>,
    ) -> ir::GlobalId {
        self.program.add_global(ir::Global {
            name: name.into(),
            size,
            align: 8,
            init,
            relocs,
            read_only: false,
            export: None,
            section: None,
        })
    }
}
