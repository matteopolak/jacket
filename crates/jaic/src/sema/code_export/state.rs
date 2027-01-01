//! State kept across exports: modified statements, message records and the pending procedures.
use std::sync::atomic::AtomicUsize;

use crate::records::Records;
use crate::sema::{
    Arc, EntityId, FileId, HashMap, HashSet, ModuleId, PathBuf, ProcId, ScopeId, Sym, TypeId, ast,
};

/// A body given to `compiler_modify_procedure`: the body record, its new statements and the
/// text their spans point into (built under `PLACEHOLDER_FILE`).
#[derive(Debug, Clone)]
pub struct Modification {
    pub body: i64,
    pub stmts: Vec<ast::Stmt>,
    pub source: Arc<str>,
}

/// Exporter state kept by a workspace's compiler between messages.
#[derive(Default)]
pub struct ExportState {
    /// The numbering of the table that holds the records whose ids are kept here.
    numbering: Option<Arc<AtomicUsize>>,
    pub(super) files: HashMap<FileId, i64>,
    pub(super) modules: HashMap<ModuleId, i64>,
    pub(super) types: HashMap<TypeId, i64>,
    pub(super) files_announced: usize,
    /// Entities before this index were considered for TYPECHECKED messages.
    pub(super) next_entity: usize,
    /// Declarations that did not resolve when a message was made, such as one that waits for a
    /// `#placeholder`: each later message tries them again.
    pub(in crate::sema) unresolved: Vec<EntityId>,
    /// Directory of the system modules (`None` inside: not known).
    pub(super) system_dir: Option<Option<PathBuf>>,
    pub(super) system_modules: HashMap<ModuleId, bool>,
    /// Procedure of each exported procedure-body record.
    pub bodies: HashMap<i64, ProcId>,
    /// Procedures whose header went out but whose body is not lowered yet:
    /// (procedure, header record, scope for type expressions). The body is reported
    /// in a later TYPECHECKED message, once lowered (like Jai, unused bodies never are).
    pub(super) pending_bodies: Vec<(ProcId, i64, ScopeId)>,
    /// How much of `ProcState::done_log` has been looked at.
    pub(super) done_seen: usize,
    /// A procedure may be reached through several aliases and call records.
    pub(super) scheduled_bodies: HashSet<ProcId>,
    pub(super) reported_headers: HashSet<ProcId>,
    /// Procedures whose header went out in a TYPECHECKED message without their body (nothing
    /// could read it, see `Contents::WithoutBodies`), and the scope their body is exported in.
    pub(super) bodiless: Vec<(ProcId, ScopeId)>,
    /// The procedure whose body `export_ready_bodies` is reporting now; the body of any other
    /// procedure is reported in its own turn, never inside a header.
    pub(super) exporting_body: Option<ProcId>,
    /// Set while the export leaves procedure bodies out of their headers.
    pub(super) omit_bodies: bool,
    /// The macros, as written, whose expansion is being exported, innermost last (`macro_expansion_block`).
    pub(super) expanding: Vec<ProcId>,
    /// What checked compile-time code of the other workspaces reads of code records
    /// (`Compiler::set_node_reads`).
    pub(super) node_reads: Option<jaic_syntax::source::NodeReads>,
    /// Set during the export of a TYPECHECKED message: members nothing reads are left out.
    pub(super) gating: bool,
    pub(super) record_reads: super::record_reads::ReadState,
    /// What the message being exported is read for (`gate`).
    pub(super) wanted: super::record_reads::Wanted,
    pub(super) reported_bodies: HashSet<ProcId>,
    /// Records of this compiler's own type descriptors (`__address`), by type.
    pub(super) own_types: HashMap<TypeId, i64>,
    /// Procedures whose header still holds the body record of before a modification.
    pub(super) superseded: HashSet<ProcId>,
    /// Modified procedures to lower again (`relower_modified`).
    pub(super) relower: Vec<ProcId>,
    /// Procedures `compiler_modify_procedure` gave new statements; their bodies export with
    /// `ALREADY_MODIFIED` set in `body_flags`.
    pub(super) modified: HashSet<ProcId>,
    /// The header record of each procedure (shared by `resolved_procedure_expression` and
    /// reported headers), by procedure and whether it is for this compiler's own
    /// compile-time code (`Exporter::own`: those types carry real descriptors).
    pub(super) resolved_headers: HashMap<(ProcId, bool), i64>,
    /// Declarations made for `resolved_declaration` of names outside the exported tree.
    pub(super) resolved_decls: HashMap<EntityId, i64>,
    /// The same for struct fields, which have no entity: by the struct's body scope and name.
    pub(super) field_decls: HashMap<(ScopeId, Sym), i64>,
    /// What each name resolved to in each scope, so an identifier used many times in a body is
    /// looked up once. Dropped whenever an entity has been added since, as a new declaration
    /// (from a metaprogram) can change what a name means.
    pub(super) name_lookups: HashMap<(ScopeId, Sym), Option<EntityId>>,
    /// The module of the file the last exported node was in.
    pub(super) last_file_module: Option<(FileId, ModuleId)>,
    /// The type a plain identifier names in a scope, by the same rules.
    pub(super) type_names: HashMap<(ScopeId, Sym), Option<TypeId>>,
    /// The entity count the cached lookups were made at.
    name_lookups_at: usize,
}

impl ExportState {
    /// Forget cached name lookups when entities were added since they were made.
    pub(super) fn refresh_name_caches(&mut self, entities: usize) {
        if self.name_lookups_at != entities {
            self.name_lookups.clear();
            self.type_names.clear();
            self.name_lookups_at = entities;
        }
    }

    /// The next export writes into `records`. The ids kept from an export into another table
    /// mean nothing there, so those records are made again.
    pub(super) fn export_into(&mut self, records: &Records) {
        let numbering = records.numbering();

        if self
            .numbering
            .replace(numbering.clone())
            .is_none_or(|old| Arc::ptr_eq(&old, &numbering))
        {
            return;
        }

        self.files.clear();
        self.modules.clear();
        self.types.clear();
        self.own_types.clear();
        self.resolved_headers.clear();
        self.resolved_decls.clear();
        self.field_decls.clear();
        self.bodies.clear();
    }

    pub(super) fn schedule_body(&mut self, p: ProcId, header: i64, scope: ScopeId) {
        if self.scheduled_bodies.insert(p) {
            self.pending_bodies.push((p, header, scope));
        }
    }

    /// The body of `p` is about to change: it is reported once more, as a new record.
    pub(super) fn report_again(&mut self, p: ProcId) {
        self.scheduled_bodies.remove(&p);
        self.reported_bodies.remove(&p);
        self.superseded.insert(p);
    }

    /// Procedures whose header was reported and whose body is still waiting.
    pub fn pending_procs(&self) -> impl Iterator<Item = ProcId> + '_ {
        self.pending_bodies.iter().map(|&(p, ..)| p)
    }
}

/// A FILE or IMPORT message: (event kind, message record).
pub type FileEvent = (i64, i64);

impl crate::sema::Compiler {
    /// The macro whose expansion `scope` is in, if any.
    pub(in crate::sema) fn macro_of_scope(&self, scope: ScopeId) -> Option<ProcId> {
        let mut owner = Some(scope);

        while let Some(current) = owner {
            let info = self.scope(current);

            if info.kind == crate::sema::scope::ScopeKind::Macro {
                return info.proc;
            }

            owner = info.parent;
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::sema::typed::{Recorded, Unit};
    use crate::sema::{Compiler, Options, ProgramSource, VirtualFs};

    #[test]
    fn kept_record_ids_last_as_long_as_the_table_they_number() {
        let mut state = super::ExportState::default();
        let mut table = crate::records::Records::default();

        state.export_into(&table);
        state.modules.insert(crate::sema::ModuleId(0), 1);

        let part = crate::records::Records::lend(&mut table);

        state.export_into(&part);
        assert_eq!(
            state.modules.len(),
            1,
            "a part lent from the table numbers with it"
        );
        state.export_into(&crate::records::Records::default());
        assert!(
            state.modules.is_empty(),
            "another table's ids mean nothing here"
        );
    }

    fn compiled(source: &str, keep: bool) -> Compiler {
        let mut options = Options::host();

        options.runtime_support = false;
        options.keep_expression_types = keep;
        let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));

        compiler
            .compile_sources(&[ProgramSource::String(source.into())])
            .unwrap();
        compiler
    }

    fn main_of(compiler: &Compiler) -> Unit {
        let main = compiler
            .pr
            .ids()
            .find(|&id| compiler.proc(id).name.as_str() == "main")
            .unwrap();

        Unit::Body(main)
    }

    #[test]
    fn a_body_has_a_tree_only_when_compile_time_code_can_read_it() {
        let kept = |source: &str, keep: bool| {
            let compiler = compiled(source, keep);

            compiler.meta.typed.has(main_of(&compiler))
        };
        let plain = "f :: () -> s64 { return 1 + 2; }\nmain :: () { f(); }\n";

        assert!(!kept(plain, false));
        assert!(kept(plain, true));
        // A source that names the call returning typed code trees, and can quote one, needs them.
        assert!(kept(
            &format!("{plain}// compiler_get_nodes code_of\n"),
            false
        ));
    }

    /// Checking a program that names a procedure does not make the procedure's signature for
    /// typed code: that lays out the types it names early, which made the check of a large
    /// project four times slower. The type is made when typed code reads the name.
    #[test]
    fn a_procedure_name_has_its_type_made_when_typed_code_reads_it() {
        let compiler = compiled(
            "Namespace :: struct { work :: () {} }\n\
             take :: (p: () -> ()) {}\n\
             main :: () { take(Namespace.work); }\n",
            true,
        );

        // The name is checked to its procedure; made eagerly, none would wait.
        assert!(
            compiler
                .meta
                .typed
                .types(main_of(&compiler))
                .any(|ty| matches!(ty, Recorded::Procedure(_)))
        );
    }
}
