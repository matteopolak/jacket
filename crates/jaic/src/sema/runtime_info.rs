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
use std::path::PathBuf;

use scope::{EntityKind, EntityState, Resolved, ScopeKind};

use super::{
    Arc, Compiler, Diagnostic, EntityId, HashSet, Result, Span, TypeId, Value, ast, ir, scope,
};
use crate::diagnostics::Code;
use crate::fxhash::HashMap;
use crate::layout::{DataLayout, Member, Packed};
use crate::sema::Output;
use crate::sema::TypeState;
use crate::types::{LayoutState, TypeKind};

const SEGMENT_DATA: u16 = 1;
const SEGMENT_RDATA: u16 = 2;

/// The tables of `__runtime_info`: of the program's types, and of its globals.
#[derive(Clone, Copy, Debug)]
pub(in crate::sema) struct DescribedData {
    /// The pointers to the type descriptors.
    types: ir::GlobalId,
    /// The array of `Global_Data_Segment_Info` records, each with one pointer: to the global it
    /// describes.
    pub(super) records: ir::GlobalId,
    /// The size of one record.
    stride: u64,
    /// `Global_Data_Info`, which holds the view of them.
    header: ir::GlobalId,
    /// Where in it the view is.
    view: u64,
}

/// What [`Compiler::take_described`] takes out of the tables.
pub(super) struct Described {
    types: Vec<ir::GlobalId>,
    /// The record of each global, with the pointer in it.
    globals: Vec<(ir::GlobalId, ir::Reloc, Vec<u8>)>,
}

impl Compiler {
    /// Empties the tables of `__runtime_info`, so that places in them, which depend on what a
    /// cache spared the compiler, name nothing. `None` when the program has no tables, or
    /// only compile-time code reads them. Globals that `live` does not mark, those only
    /// compile-time code used, are not in the program and are left out for good.
    pub(super) fn take_described(&mut self, live: &[bool]) -> Option<Described> {
        let DescribedData {
            types,
            records,
            stride,
            header,
            view,
        } = self
            .out
            .described_data
            .filter(|data| live[data.header.0 as usize])?;
        let layout = self.options.layout();
        let info = &mut self.out.program.globals[header.0 as usize].init;

        layout.write_view(&mut info[view as usize..], 0, 0);

        let types = std::mem::take(&mut self.out.program.globals[types.0 as usize].relocs)
            .into_iter()
            .filter_map(|reloc| match reloc.target {
                ir::RelocTarget::Global(info) => Some(info),
                _ => None,
            })
            .collect();
        let table = &mut self.out.program.globals[records.0 as usize];
        let bytes = std::mem::take(&mut table.init);
        let mut globals = Vec::new();

        table.size = 0;

        for mut reloc in std::mem::take(&mut table.relocs) {
            let ir::RelocTarget::Global(global) = reloc.target else {
                continue;
            };
            let at = reloc.offset / stride * stride;

            if live[global.0 as usize] {
                reloc.offset -= at;
                globals.push((
                    global,
                    reloc,
                    bytes[at as usize..][..stride as usize].to_vec(),
                ));
            }
        }

        Some(Described {
            types,
            globals,
        })
    }

    /// Where the type table has `ty`: the types of no declaration first, then the others in the
    /// order they are declared in, file by file. Not by number, which depends on what a cache
    /// spared the compiler.
    fn table_place(&self, ty: TypeId) -> (Option<(PathBuf, u32)>, String, String) {
        let declared = self.ty.types.declaration(ty).map(|span| {
            let source = self.src.sources.get(span.file);

            (source.path.to_path().into_owned(), span.start)
        });

        let mut shape = String::new();

        self.type_shape(ty, &mut shape);
        (declared, self.ty.types.full_name(ty), shape)
    }

    /// What tells apart two types of one name: the flags of the procedure types in it.
    fn type_shape(&self, ty: TypeId, out: &mut String) {
        use std::fmt::Write;

        use crate::types::TypeKind;

        match self.ty.types.kind(ty) {
            TypeKind::Pointer(to) => self.type_shape(*to, out),
            TypeKind::Array {
                elem, ..
            } => self.type_shape(*elem, out),
            TypeKind::Proc(p) => {
                let flags = [
                    p.c_varargs,
                    p.c_call,
                    p.no_context,
                    p.non_pod_return,
                    p.cpp_method,
                ];
                let _ = write!(out, "{:?}{:?}", flags, p.variadic);

                for &t in p.params.iter().chain(&p.returns) {
                    out.push('(');
                    self.type_shape(t, out);
                }
            }
            _ => {}
        }
    }

    /// The types a table lists now and their descriptors, in the order of [`Self::table_place`]. The
    /// table is made again whenever there are new types, and the place of a type never changes: only
    /// the new ones are looked at.
    fn types_for_table(&mut self) -> Vec<(TypeId, ir::GlobalId)> {
        let mut ranks = std::mem::take(&mut self.ty.table_ranks);

        ranks.resize(self.ty.types.count(), u32::MAX);

        let unfinished = &self.ty.snapshot_unfinished;
        let is_finished = |ty: &TypeId| unfinished.binary_search(ty).is_err();
        let mut new: Vec<TypeId> = self
            .ty
            .infos
            .keys()
            .copied()
            .filter(|ty| ranks[ty.0 as usize] == u32::MAX && is_finished(ty))
            .collect();

        if !new.is_empty() {
            let place = |ty: TypeId| (self.table_place(ty), ty);
            let known = &self.ty.table_order;
            let order = if new.len() * 8 > known.len() {
                new.extend(known);
                new.sort_by_cached_key(|&ty| place(ty));
                new
            } else {
                let mut order = Vec::with_capacity(known.len() + new.len());
                let mut rest = &known[..];

                new.sort_by_cached_key(|&ty| place(ty));

                for ty in new {
                    let this = place(ty);
                    let (before, after) =
                        rest.split_at(rest.partition_point(|&other| place(other) < this));

                    order.extend(before);
                    order.push(ty);
                    rest = after;
                }

                order.extend(rest);
                order
            };

            for (rank, ty) in order.iter().enumerate() {
                ranks[ty.0 as usize] = rank as u32;
            }

            self.ty.table_order = order;
        }

        self.ty.table_ranks = ranks;

        let unfinished = &self.ty.snapshot_unfinished;

        self.ty
            .table_order
            .iter()
            .filter(|ty| unfinished.binary_search(ty).is_err())
            .filter_map(|&ty| Some((ty, *self.ty.infos.get(&ty)?)))
            .collect()
    }

    /// Fills the tables of `__runtime_info` again, once the keys of the globals are settled.
    pub(super) fn describe_program(&mut self, described: Described) {
        let Some(DescribedData {
            types,
            records,
            stride,
            header,
            view,
        }) = self.out.described_data
        else {
            return;
        };
        let Described {
            types: mut infos,
            mut globals,
        } = described;
        let layout = self.options.layout();
        let described_types: HashMap<ir::GlobalId, TypeId> = self
            .ty
            .infos
            .iter()
            .map(|(&ty, &info)| (info, ty))
            .collect();
        let keys = &self.out.program.global_keys;

        infos.sort_by_cached_key(|&info| {
            let place = described_types.get(&info).map(|&ty| self.table_place(ty));

            (place, keys[info.0 as usize])
        });

        let program = &mut self.out.program;

        program.globals[types.0 as usize].relocs = pointers_to(&infos, layout.ptr_bytes());

        // These four are described too, so they need a key that says what they hold before the
        // globals are put in order, and another once the table is filled.
        let ours: Vec<ir::GlobalId> = (self.out.runtime_info.into_iter())
            .chain([header, records, types])
            .collect();

        program.rekey_globals(&ours);
        globals.sort_by_key(|&(global, ..)| program.global_keys[global.0 as usize]);

        let count = globals.len() as u64;
        let table = &mut program.globals[records.0 as usize];

        table.size = count * stride;

        for (i, (_, mut reloc, bytes)) in globals.into_iter().enumerate() {
            reloc.offset += i as u64 * stride;
            table.relocs.push(reloc);
            table.init.extend(bytes);
        }

        let info = &mut program.globals[header.0 as usize].init;

        layout.write_view(&mut info[view as usize..], count, 0);
        program.rekey_globals(&ours);
    }
}

/// The relocations of an array of pointers to `targets`.
fn pointers_to(targets: &[ir::GlobalId], pointer: u64) -> Vec<ir::Reloc> {
    (0..)
        .zip(targets)
        .map(|(i, &target)| ir::Reloc {
            offset: i * pointer,
            target: ir::RelocTarget::Global(target),
            addend: 0,
        })
        .collect()
}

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
        let mut text = crate::display_base().map_or_default(|dir| dir.display().to_string());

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

        let mut infos: Vec<(TypeId, ir::GlobalId)> = self
            .ty
            .infos
            .iter()
            .filter(|(t, _)| !self.ty.snapshot_infos.contains(t))
            .map(|(&t, &g)| (t, g))
            .collect();

        infos.sort_by_cached_key(|&(t, _)| (self.table_place(t), t));

        let types: Vec<ir::GlobalId> = infos.into_iter().map(|(_, g)| g).collect();
        let layout = self.options.layout();
        let pointer = layout.ptr_bytes();
        let table = self.out.data_global(
            "__runtime_info.type_table",
            types.len() as u64 * pointer,
            vec![0; types.len() * pointer as usize],
            pointers_to(&types, pointer),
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

        self.out.described_data = Some(DescribedData {
            types: table,
            records: segments,
            stride: segment.size,
            header: gdi,
            view: segment_view,
        });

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
    ///
    /// The code that asks may be what a type still waits for: its size, a member's default, an
    /// enum's value. That type is left out, and a later call that finds it finished makes the
    /// table again. Describing a type can run such code too, so passes nest; each describes the
    /// types the ones around it have not begun.
    ///
    /// An error is the compiler's own: something the module cache answered cannot be made again.
    pub fn refresh_type_table(&mut self) -> Result<()> {
        let key = (
            self.ns.entities.len(),
            self.ty.types.count(),
            self.ty.infos.len(),
        );

        if self.ty.taken.is_empty()
            && key == self.ty.snapshot_key
            && (self.ty.snapshot_unfinished.is_empty()
                || self.ty.snapshot_unfinished == self.ty.unfinished())
        {
            return Ok(());
        }

        self.recheck_taken()?;
        crate::stats::TYPE_TABLE_PASSES.bump();
        let span = Span::NONE;

        // The pass around this one has just resolved the declarations there were.
        let first = if self.ty.in_snapshot {
            self.ty.snapshot_declared
        } else {
            0
        };

        self.resolve_declared_types(first);
        self.ty.snapshot_declared = self.ns.entities.len();
        let outer = std::mem::replace(&mut self.ty.in_snapshot, true);
        let mut index = 0;

        while index < self.ty.types.count() {
            let ty = TypeId(index as u32);

            index += 1;

            // One that a table has listed has its descriptor, unless that is being built again.
            let listed = self
                .ty
                .table_ranks
                .get(ty.0 as usize)
                .is_some_and(|&rank| rank != u32::MAX);

            if listed && !self.ty.failed_infos.contains_key(&ty) {
                continue;
            }

            if !self.ty.describable_now(ty) {
                continue;
            }

            // A descriptor that cannot be built yet is left out.
            let _ = self.describe_type(ty, span);
        }

        self.ty.in_snapshot = outer;

        self.ty.snapshot_unfinished = self.ty.unfinished();

        let entries = self.types_for_table();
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
        Ok(())
    }

    /// Resolve the plain structs and enums declared at file, module and root level, so their
    /// types exist even when nothing named them yet. Starts at the entity `first`.
    fn resolve_declared_types(&mut self, first: usize) {
        self.find_declared_types();

        let mut index = self
            .ty
            .declared_types
            .partition_point(|id| (id.0 as usize) < first);

        while let Some(&id) = self.ty.declared_types.get(index) {
            index += 1;

            if self.is_settled_type(id) {
                continue;
            }

            let span = self.entity(id).span;

            if let Ok(Resolved::Const {
                value: Value::Type(t),
                ..
            }) = self.resolve_entity(id)
                && let TypeKind::Struct(s) = *self.ty.types.kind(t)
            {
                let _ = self.layout_struct(s, span);
            }

            // Resolving one may have declared more.
            self.find_declared_types();
        }
    }

    /// Whether resolving the declared type `id` and laying it out would change nothing: it is laid
    /// out, or that failed and would fail again, and no one is to be told what it was made from.
    fn is_settled_type(&self, id: EntityId) -> bool {
        let EntityState::Done(Resolved::Const {
            value: Value::Type(t),
            ..
        }) = &self.entity(id).state
        else {
            return false;
        };
        let made_from = &self.out.runtime_storage_dependencies;

        if self.epochs.run_made.contains(&id)
            || self.epochs.target_made.contains(&id)
            || self.diag.dependencies.bindings.contains_key(&id)
            || made_from.entities.contains_key(&id)
        {
            return false;
        }

        let TypeKind::Struct(s) = *self.ty.types.kind(*t) else {
            return true;
        };

        match self.ty.types.struct_info(s).layout {
            // Laying out a struct also describes the types that waited for one.
            LayoutState::Done => {
                self.ty.deferred_infos.is_empty() && !made_from.layouts.contains_key(&s)
            }
            LayoutState::Pending => {
                !self.ty.members_collecting.contains(&s) && self.layout_failure(s).is_some()
            }
            LayoutState::InProgress => false,
        }
    }

    /// Adds the plain structs and enums among the entities made since the last call to
    /// `declared_types`. What an entity declares does not change, so each is looked at once.
    fn find_declared_types(&mut self) {
        for index in self.ty.declared_types_seen..self.ns.entities.len() {
            let id = EntityId(index as u32);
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

            if plain {
                self.ty.declared_types.push(id);
            }
        }

        self.ty.declared_types_seen = self.ns.entities.len();
    }
}

impl TypeState {
    /// The descriptors that code run now may read before they hold all they will.
    pub(in crate::sema) fn unfinished_infos(&self) -> Vec<crate::ir::GlobalId> {
        self.building_infos
            .iter()
            .map(|&(_, g)| g)
            .chain(self.failed_infos.values().copied())
            .chain(
                self.enum_member_scopes
                    .keys()
                    .filter_map(|ty| self.infos.get(ty).copied()),
            )
            .collect()
    }

    /// The types the compiler is in the middle of, in order: their layout, their enum members or
    /// their descriptor.
    fn unfinished(&self) -> Vec<TypeId> {
        let building: HashSet<TypeId> = self.building_infos.iter().map(|&(ty, _)| ty).collect();

        (0..self.types.count())
            .map(|index| TypeId(index as u32))
            .filter(|ty| {
                building.contains(ty)
                    || match self.types.kind(*ty) {
                        TypeKind::Struct(s) => {
                            self.types.struct_info(*s).layout == LayoutState::InProgress
                        }
                        TypeKind::Enum(_) => self.enum_member_scopes.contains_key(ty),
                        _ => false,
                    }
            })
            .collect()
    }

    /// A type the table can describe without resolving anything further: not a template or
    /// compile-time-only entity, a struct only once it is laid out and an enum once
    /// its members are known.
    fn describable_now(&self, ty: TypeId) -> bool {
        match self.types.kind(ty) {
            TypeKind::Struct(s) => self.types.struct_info(*s).layout == LayoutState::Done,
            TypeKind::Enum(_) => !self.enum_member_scopes.contains_key(&ty),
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
