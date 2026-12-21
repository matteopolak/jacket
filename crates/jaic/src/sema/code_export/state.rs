//! State kept across exports: modified statements, expression types and the pending procedures.
use crate::ide::Recorder;
use crate::sema::{
    Arc, Compiler, EntityId, FileId, HashMap, HashSet, ModuleId, PathBuf, ProcId, ScopeId, Span,
    Sym, TypeId, ast,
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
    pub(super) files: HashMap<FileId, i64>,
    pub(super) modules: HashMap<ModuleId, i64>,
    pub(super) types: HashMap<TypeId, i64>,
    pub(super) files_announced: usize,
    /// Entities before this index were considered for TYPECHECKED messages.
    pub(super) next_entity: usize,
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
    /// What checked compile-time code of the other workspaces reads of code records
    /// (`Compiler::set_node_reads`).
    pub(super) node_reads: Option<jaic_syntax::source::NodeReads>,
    /// Set during the export of a TYPECHECKED message: members nothing reads are left out.
    pub(super) gating: bool,
    /// Whether a struct is a code record, by struct (its name when it is).
    pub(super) record_structs: HashMap<crate::types::StructId, Option<Sym>>,
    pub(super) reported_bodies: HashSet<ProcId>,
    /// Records of this compiler's own type descriptors (`__address`), by type.
    pub(super) own_types: HashMap<TypeId, i64>,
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
    /// The polymorph instances made for each call (by the call's span), so a call's
    /// `resolved_procedure_expression` is the instance it called, not the generic procedure.
    pub call_instances: HashMap<Span, Vec<ProcId>>,
    /// Checked results, scoped to a concrete procedure instance. Repeated source
    /// spans with incompatible expansion types are ambiguous rather than guessed.
    pub(in crate::sema) expression_types: HashMap<ProcId, ExpressionTypes>,
    /// Checked constants and defaults owned by a file or concrete struct scope.
    pub(in crate::sema) scope_expression_types: HashMap<ScopeId, ExpressionTypes>,
    pub(super) code_expression_types: HashMap<usize, ExpressionTypes>,
}

#[derive(Clone, Copy)]
pub(in crate::sema) enum ExpressionOwner {
    Procedure(ProcId),
    Scope(ScopeId),
    Code(usize),
}

/// The types a body's expressions checked to, in checking order. Only a metaprogram reading
/// the body's code asks for them, so checking just appends; the by-span table behind
/// `get` is built on a read, and again if more were recorded since.
#[derive(Default)]
pub(in crate::sema) struct ExpressionTypes {
    log: Vec<(Span, Recorded, bool)>,
    /// Whether `log` has a procedure name that has not been given its type.
    unsettled: bool,
    table: std::cell::RefCell<(usize, HashMap<Span, ExpressionTypeHistory>)>,
}

/// What checking an expression left for its type.
#[derive(Clone, Copy)]
pub(in crate::sema) enum Recorded {
    Type(TypeId),
    /// A name standing for one procedure. Its type is made when typed code reads it
    /// (`Compiler::settle_expression_types`): making it while checking would lay out the types
    /// the signature names before the program is ready for them.
    Procedure(ProcId),
    /// A procedure name that had no type to give.
    Unknown,
}

impl From<TypeId> for Recorded {
    fn from(ty: TypeId) -> Self {
        Self::Type(ty)
    }
}

impl From<ProcId> for Recorded {
    fn from(procedure: ProcId) -> Self {
        Self::Procedure(procedure)
    }
}

struct ExpressionTypeHistory {
    previous: Option<TypeId>,
    current: TypeId,
    ambiguous: bool,
}

impl ExpressionTypes {
    pub(in crate::sema) fn record(&mut self, span: Span, ty: Recorded) {
        self.unsettled |= matches!(ty, Recorded::Procedure(_));
        self.log.push((span, ty, false));
    }

    /// The procedure names recorded and not yet given their type: (entry, name, span).
    fn pending(&self) -> Vec<(usize, ProcId, Span)> {
        if !self.unsettled {
            return Vec::new();
        }

        self.log
            .iter()
            .enumerate()
            .filter_map(|(at, &(span, ty, _))| match ty {
                Recorded::Procedure(procedure) => Some((at, procedure, span)),
                _ => None,
            })
            .collect()
    }

    /// Gives the entry `at` that `pending` listed its type.
    fn settle(&mut self, at: usize, ty: Option<TypeId>) {
        self.log[at].1 = ty.map_or(Recorded::Unknown, Recorded::Type);
        *self.table.borrow_mut() = (0, HashMap::default());
    }

    /// Settle the most recent check, keeping earlier expansions separate. Logging remains
    /// constant-time; the exporter builds the lookup only when a metaprogram reads it.
    pub(in crate::sema) fn refine(&mut self, span: Span, ty: Recorded) {
        self.log.push((span, ty, true));
    }

    /// `Some(None)`: completed checks at this span have incompatible contextual types.
    pub(in crate::sema) fn get(&self, span: Span) -> Option<Option<TypeId>> {
        let mut table = self.table.borrow_mut();

        if table.0 != self.log.len() {
            let (done, map) = &mut *table;

            for &(span, ty, refine) in &self.log[*done..] {
                let Recorded::Type(ty) = ty else {
                    continue;
                };

                if refine {
                    if let Some(history) = map.get_mut(&span) {
                        history.current = ty;
                    }
                } else {
                    map.entry(span)
                        .and_modify(|history| {
                            history.ambiguous |=
                                history.previous.is_some_and(|t| t != history.current);
                            history.previous = Some(history.current);
                            history.current = ty;
                        })
                        .or_insert(ExpressionTypeHistory {
                            previous: None,
                            current: ty,
                            ambiguous: false,
                        });
                }
            }

            *done = self.log.len();
        }

        table.1.get(&span).map(|history| {
            (!history.ambiguous && history.previous.is_none_or(|t| t == history.current))
                .then_some(history.current)
        })
    }
}

impl ExportState {
    /// Whether the member `field` of the record `record` is read, or does not need to be
    /// (outside a TYPECHECKED message everything is exported).
    pub(super) fn reads(&self, record: &str, field: &str) -> bool {
        !self.gating
            || self
                .node_reads
                .as_ref()
                .is_none_or(|reads| reads.wants(record, field))
    }

    pub(in crate::sema) fn expression_types_mut(
        &mut self,
        owner: ExpressionOwner,
    ) -> &mut ExpressionTypes {
        match owner {
            ExpressionOwner::Procedure(p) => self.expression_types.entry(p).or_default(),
            ExpressionOwner::Scope(scope) => self.scope_expression_types.entry(scope).or_default(),
            ExpressionOwner::Code(code) => self.code_expression_types.entry(code).or_default(),
        }
    }

    fn expression_types_if_any(&mut self, owner: ExpressionOwner) -> Option<&mut ExpressionTypes> {
        match owner {
            ExpressionOwner::Procedure(p) => self.expression_types.get_mut(&p),
            ExpressionOwner::Scope(scope) => self.scope_expression_types.get_mut(&scope),
            ExpressionOwner::Code(code) => self.code_expression_types.get_mut(&code),
        }
    }

    /// Forget cached name lookups when entities were added since they were made.
    pub(super) fn refresh_name_caches(&mut self, entities: usize) {
        if self.name_lookups_at != entities {
            self.name_lookups.clear();
            self.type_names.clear();
            self.name_lookups_at = entities;
        }
    }

    pub(super) fn schedule_body(&mut self, p: ProcId, header: i64, scope: ScopeId) {
        if self.scheduled_bodies.insert(p) {
            self.pending_bodies.push((p, header, scope));
        }
    }

    /// Procedures whose header was reported and whose body is still waiting.
    pub fn pending_procs(&self) -> impl Iterator<Item = ProcId> + '_ {
        self.pending_bodies.iter().map(|&(p, ..)| p)
    }
}

/// Where an expression is checked, as far as recording its type reads it.
#[derive(Clone, Copy)]
pub(in crate::sema) struct Expression {
    pub code: Option<usize>,
    pub proc: Option<ProcId>,
    pub scope: Option<ScopeId>,
    pub type_only: bool,
}

impl Expression {
    /// An expression of a constant evaluated in `scope`, outside any procedure.
    pub(in crate::sema) fn constant_in(scope: ScopeId) -> Self {
        Self {
            code: None,
            proc: None,
            scope: Some(scope),
            type_only: false,
        }
    }
}

/// A FILE or IMPORT message: (event kind, message record).
pub type FileEvent = (i64, i64);

impl crate::sema::Compiler {
    /// Gives the procedure names recorded for `owner` their types, so a read of the types finds
    /// them. A name whose procedure has no type (its signature fails) has none.
    pub(in crate::sema) fn settle_expression_types(&mut self, owner: ExpressionOwner) {
        let Some(pending) = self
            .meta
            .export
            .expression_types_if_any(owner)
            .map(|types| {
                // Names the lookups below record are for the next call.
                let pending = types.pending();

                types.unsettled = false;
                pending
            })
        else {
            return;
        };

        for (at, procedure, span) in pending {
            let ty = self.proc_type(procedure, span).ok();

            self.meta.export.expression_types_mut(owner).settle(at, ty);
        }
    }

    /// Retain actual semantic results; exporting syntax must not recheck it in another scope.
    pub(in crate::sema) fn record_expression_type(
        &mut self,
        f: &crate::sema::lower::FnCtx,
        span: Span,
        ty: impl Into<Recorded>,
        refine: bool,
    ) {
        let ty = ty.into();
        let at = Expression {
            code: f.expression_code,
            proc: f.proc,
            scope: f.expression_scope,
            type_only: f.type_only,
        };

        self.record_expression_type_in(at, span, ty, refine);

        // A macro is checked where it is expanded, in the caller's procedure, and typed code
        // reports its own body: what it has in each expansion is kept for the macro too.
        if let Some(macro_proc) = f
            .deferred_macro
            .or_else(|| f.macros.last().map(|frame| frame.proc))
            && at.code.is_none()
        {
            self.record_expression_type_in(
                Expression {
                    proc: Some(macro_proc),
                    scope: None,
                    ..at
                },
                span,
                ty,
                refine,
            );
        }
    }

    /// Whether the type of an expression held as `at` says is kept. Only code export reads these
    /// types: a code tree being exported always records, a procedure body or constant only when
    /// compile-time code can ask for typed trees.
    pub(in crate::sema) fn expression_types_wanted(&self, at: Expression) -> bool {
        (at.code.is_some()
            || (!at.type_only
                && (self.options.keep_expression_types()
                    || self.src.sources.may_export_typed_code())))
            && !self.ed.sketching()
    }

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

    /// `record_expression_type` for an expression a function context would hold as `at` says,
    /// when none is built because the answer is known without one.
    pub(in crate::sema) fn record_expression_type_in(
        &mut self,
        at: Expression,
        span: Span,
        ty: impl Into<Recorded>,
        refine: bool,
    ) {
        let ty = ty.into();

        if !self.expression_types_wanted(at) || matches!(ty, Recorded::Type(TypeId::COMPILE_TIME)) {
            return;
        }

        let mut procedure = at.proc;
        let mut owner = at.scope;

        if procedure.is_none() {
            while let Some(scope) = owner {
                let info = self.scope(scope);

                use crate::sema::scope::ScopeKind;

                match info.kind {
                    ScopeKind::Struct(_)
                    | ScopeKind::StructParams
                    | ScopeKind::File
                    | ScopeKind::Module
                    | ScopeKind::Root => break,
                    ScopeKind::Proc if info.proc.is_some() => {
                        procedure = info.proc;
                        break;
                    }
                    _ => owner = info.parent,
                }
            }
        }

        let owner = if let Some(code) = at.code {
            ExpressionOwner::Code(code)
        } else if let Some(procedure) = procedure {
            ExpressionOwner::Procedure(procedure)
        } else if let Some(scope) = owner {
            ExpressionOwner::Scope(scope)
        } else {
            return;
        };

        let types = self.meta.export.expression_types_mut(owner);

        if refine {
            types.refine(span, ty);
        } else {
            types.record(span, ty);
        }
    }
}

impl Compiler {
    /// The code record `s` is, by name (`Code_Declaration`, `Typechecked`), or `None`.
    fn code_record_name(&mut self, s: crate::types::StructId) -> Option<Sym> {
        if let Some(&known) = self.meta.export.record_structs.get(&s) {
            return known;
        }

        let name = self.ty.types.struct_info(s).name;
        let text = name.as_str();
        let base = text.split('(').next().unwrap_or(text);
        let record = (base.starts_with("Code_")
            || matches!(base, "Typechecked" | "Message_Typechecked"))
        .then(|| Sym::intern(base));

        self.meta.export.record_structs.insert(s, record);
        record
    }

    /// Checked code reads member `index` of struct `s`: if `s` is a code record, remember it,
    /// so a TYPECHECKED message of another workspace builds only what its code reads.
    pub(in crate::sema) fn note_member_read(&mut self, s: crate::types::StructId, index: usize) {
        let Some(record) = self.code_record_name(s) else {
            return;
        };
        let Some(field) = self.ty.types.struct_info(s).fields[index].name else {
            return;
        };

        self.src
            .sources
            .note_node_read(record.as_str(), field.as_str());
    }

    /// Checked code asks for the type information of `ty` (`type_info`, boxing into `Any`): it
    /// can read every member of a code record that way, through a pointer to one as well.
    pub(in crate::sema) fn note_type_reflected(&mut self, ty: TypeId) {
        let ty = self.ty.types.pointee(ty).unwrap_or(ty);
        let ty = self.ty.types.repr_struct(ty);
        let Some(s) = self.ty.types.as_struct(ty) else {
            return;
        };

        if let Some(record) = self.code_record_name(s) {
            self.src.sources.note_node_read(record.as_str(), "*");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::sema::{Compiler, Options, ProgramSource, VirtualFs};

    #[test]
    fn expression_types_are_kept_only_when_compile_time_code_can_read_them() {
        let kept = |source: &str, keep: bool| {
            let mut options = Options::host();

            options.runtime_support = false;
            options.keep_expression_types = keep;
            let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));

            compiler
                .compile_sources(&[ProgramSource::String(source.into())])
                .unwrap();
            !compiler.meta.export.expression_types.is_empty()
        };
        let plain = "f :: () -> s64 { return 1 + 2; }\nmain :: () { f(); }\n";

        assert!(!kept(plain, false));
        assert!(kept(plain, true));
        // A source that names the call returning typed code trees needs them.
        assert!(kept(&format!("{plain}// compiler_get_nodes\n"), false));
    }

    /// Checking a program that names a procedure does not make the procedure's signature for
    /// typed code: that lays out the types it names early, which made the check of a large
    /// project four times slower. The type is made when typed code reads the name.
    #[test]
    fn a_procedure_name_has_its_type_made_when_typed_code_reads_it() {
        let mut options = Options::host();

        options.runtime_support = false;
        options.keep_expression_types = true;
        let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));

        compiler
            .compile_sources(&[ProgramSource::String(
                "Namespace :: struct { work :: () {} }\n\
                 take :: (p: () -> ()) {}\n\
                 main :: () { take(Namespace.work); }\n"
                    .into(),
            )])
            .unwrap();

        let main = compiler
            .pr
            .ids()
            .find(|&id| compiler.proc(id).name.as_str() == "main")
            .unwrap();
        let owner = ExpressionOwner::Procedure(main);
        let pending = compiler.meta.export.expression_types_mut(owner).pending();

        // The names are checked to their procedures; made eagerly, none would wait.
        assert!(!pending.is_empty());

        compiler.settle_expression_types(owner);

        for (_, procedure, span) in pending {
            let ty = compiler.proc_type(procedure, span).unwrap();

            assert_eq!(
                compiler.meta.export.expression_types_mut(owner).get(span),
                Some(Some(ty))
            );
        }

        assert!(
            compiler
                .meta
                .export
                .expression_types_mut(owner)
                .pending()
                .is_empty()
        );
    }

    #[test]
    fn contextual_refinements_preserve_expansion_ambiguity_across_reads() {
        let mut types = ExpressionTypes::default();
        let at = Span::NONE;

        types.record(at, TypeId::S64.into());
        types.refine(at, TypeId::U8.into());
        assert_eq!(types.get(at), Some(Some(TypeId::U8)));
        types.record(at, TypeId::S64.into());
        types.refine(at, TypeId::U8.into());
        assert_eq!(types.get(at), Some(Some(TypeId::U8)));
        types.record(at, TypeId::S64.into());
        types.refine(at, TypeId::U16.into());
        assert_eq!(types.get(at), Some(None));
        types.refine(at, TypeId::U8.into());
        assert_eq!(types.get(at), Some(Some(TypeId::U8)));
        types.record(at, TypeId::U16.into());
        types.record(at, TypeId::U8.into());
        assert_eq!(types.get(at), Some(None));
    }
}
