//! What an editor analysis records: references, hovers, layouts and the indexes over them.
use std::path::PathBuf;
use std::sync::Arc;

mod members;

use members::MemberIndex;

use super::owned::{Contributions, Keyed, Located, OwnedLog, OwnedSet, Owner};
use crate::ast;
use crate::diagnostics::Diagnostic;
use crate::fxhash::HashMap;
use crate::fxhash::HashSet;
use crate::intern::Sym;
use crate::sema::ModuleId;
use crate::sema::scope::{EntityId, ScopeId};
use crate::sema::value::ProcId;
use crate::shared::Shared;
use crate::source::FileId;
use crate::source::Span;
use crate::types::StructId;
use crate::types::TypeId;

/// Lengths of `IdeFacts::refs`, `Compiler::entities` and `Compiler::procs` at a point.
#[derive(Clone, Copy, Debug)]
pub struct SketchMark {
    pub refs: usize,
    pub entities: usize,
    pub procs: usize,
}

/// Which sources an analysis records facts for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IdeRoot {
    /// A file, or every file in a folder and below it. Compared by path components, both as
    /// the source was named and canonically, so separators and `.`/`..` spellings agree.
    Under(PathBuf),
    /// Every source without a file on disk (`#import,string`, `add_build_string`, `<input>`).
    Virtual,
}

impl IdeRoot {
    /// Names the file, or the folder and everything below it, at `path`.
    pub fn under(path: impl Into<PathBuf>) -> Self {
        IdeRoot::Under(path.into())
    }
}

/// Which procedures only the compiler's own runs (`#run`, constant initializers) reach, and the
/// callee each single-block run ends with.
#[derive(Clone, Debug, Default)]
pub struct CompileTimeReach {
    pub only: HashSet<ProcId>,
    pub finals: HashSet<crate::ir::FuncId>,
}

/// Everything one analysis records about the sources it covers: references, scopes, expansions,
/// calls and lifetime data. Created by `IdeFacts::new` and filled in by the compiler while `Editor`
/// records.
#[derive(Default)]
pub struct IdeFacts {
    /// Per-analysis missing filesystem discovery; never a placeholder or failed module body.
    pub(super) missing_modules: HashMap<(ScopeId, Span), IdeMissingModule>,
    /// The folders and files facts are recorded under, as a set so a path is matched by
    /// looking up each of its ancestors rather than comparing against every root.
    pub(super) under: HashSet<PathBuf>,
    /// Whether in-memory sources are recorded.
    pub(super) virtual_root: bool,
    /// Record every file on disk except those under this folder (`IdeFacts::outside`).
    pub(super) outside: Option<PathBuf>,
    /// Files recorded wherever they are: the open documents, as `FileSystem::canonical` keys.
    pub(super) files: Vec<PathBuf>,
    /// The tree of each open document, parsed for this compile alone: what
    /// `Compiler::ide_rebase_file` moves when the document's text changed.
    pub(crate) trees: HashMap<FileId, Arc<crate::parser::SharedParse>>,
    /// Which file each item of the compiler's tables holds the syntax of, for a rebase.
    pub(crate) rebase_runs: super::rebase::runs::RebaseRuns,
    pub(super) wanted: HashMap<FileId, bool>,
    /// The exact body associated with an IDE-final lenient failure. Replacing a
    /// procedure's AST invalidates that failure even without another source load.
    pub(crate) failed_body_lits: HashMap<ProcId, Arc<ast::ProcLit>>,
    /// Every identifier recorded, in the order checking reached them (a polymorphic body's
    /// each time it is checked), each under the owner that recorded it.
    pub refs: OwnedLog<IdeRef>,
    /// Static filter selectors may denote an entire exported overload set.
    pub(super) filter_targets: HashMap<Span, Vec<EntityId>>,
    /// Each scope with the source span it covers.
    pub scopes: OwnedLog<(Span, ScopeId)>,
    /// What `#insert`, `#run`, `#if` and macro calls produced (see `ide::meta`).
    pub(crate) expansion_notes: Contributions<
        (Span, crate::ide::meta::IdeExpansionKind),
        (u64, crate::ide::meta::IdeExpansion),
    >,
    /// Counts the first notes of `expansion_notes`, to list expansions in the order they began.
    pub(crate) expansion_clock: u64,
    /// Keep the whole text of each `#insert` in `insert_sources`: `expansions` cuts long texts
    /// for display, which a reader that parses the text cannot accept.
    pub keep_insert_text: bool,
    /// Each `#insert`'s operand, with the span from the directive and the whole text it produced.
    /// Only while `keep_insert_text` is set.
    pub(crate) insert_sources: Contributions<Span, (Span, String)>,
    /// Calls and the procedure and parameters they resolved to, as each owner checked them: a
    /// call is recorded once per owner (a polymorphic body's calls once per instance), and
    /// `calls()` lists the first of each span.
    calls: OwnedLog<crate::ide::meta::IdeCall>,
    /// The spans of `calls`, each with the owners that recorded a call there, so an owner
    /// records a call once.
    call_spans: OwnedSet<Span>,
    /// The indices in `calls` of the first call at each span, up to `MAX_CALLS` of them; worked
    /// out on first use after `calls` changes.
    visible_calls: std::cell::OnceCell<Vec<u32>>,
    /// String literals read for `@Interpolates` holes.
    pub(crate) interpolation_notes: OwnedLog<crate::ide::meta::IdeInterpolation>,
    /// Compile-time code that read notes, this compiler's and (after `share_note_reads`) the
    /// other workspaces' of the check.
    pub(crate) note_reader_notes: OwnedLog<crate::ide::note_readers::NoteReader>,
    /// The procedure each direct call expression resolved to, in any file (`None`: checks of it
    /// disagreed, as instances of a polymorphic procedure can). See `never_returns.rs`.
    pub(crate) callees: Contributions<Span, Option<ProcId>>,
    /// The parameters each call passed an argument for, by call span (see `references_out.rs`).
    pub(crate) passed: Contributions<Span, Vec<String>>,
    /// Actual selections, before per-site merging or display limits discard instances.
    pub(crate) selected_polymorphs: OwnedSet<ProcId>,
    /// The library procedures each owner used whose bodies are checked only for those that
    /// use them (`Compiler::library_body`).
    pub(crate) needed_bodies: OwnedSet<ProcId>,
    /// The names each procedure body looked up, and the scope it looked from: what a new or
    /// removed declaration of the name can change the check of (`Compiler::ide_bodies_looking_up`).
    pub(crate) lookups: OwnedSet<(ScopeId, Sym)>,
    pub(crate) polymorph_summaries: Option<Vec<super::IdePolymorph>>,
    /// Procedures whose body expanded a macro that returns from its caller.
    pub(crate) macro_returners: OwnedSet<ProcId>,
    /// Actual custom-iteration selections per keyword, across real instantiations.
    /// `None` means an ambiguous selection; sketches never populate this map.
    pub(crate) for_expansions: Contributions<Span, Option<Vec<ProcId>>>,
    /// The implicit `it` and `it_index` of loops that name neither, by the start of the iterated
    /// expression, with their types. `None`: instances of the loop disagree.
    pub(crate) loop_hints: Contributions<Span, Option<LoopHint>>,
    /// The compile-time output channel, to tell what each `#run` printed.
    pub output: Option<Shared<crate::interp::SandboxHost>>,
    /// Entity the named expression being checked resolved to (set by identifier
    /// lookup or explicit module-member lookup, after resolving its operand).
    pub(crate) last_entity: Option<(Span, EntityId)>,
    /// The type of each `#run` expression that checked but failed when run, by its span: a
    /// constant it initializes still has that type for member accesses on it.
    pub(crate) failed_runs: Contributions<Span, TypeId>,
    /// Field the identifier being checked reached through a `using` (set by `check_ident`).
    pub(crate) last_using_member: Option<Sym>,
    /// Names of a type that is neither a struct nor an enum (a polymorph's `T`, an alias of a
    /// builtin): the constant each resolved to, for go to definition.
    pub(crate) type_names: Contributions<Span, EntityId>,
    /// Procedure type parameter names already recorded.
    pub(crate) param_names: OwnedSet<Span>,
    /// Where `ide_sketch_polymorphs` began: the refs, entities and procedures from there on
    /// come from sketches with stand-in types, which lints skip.
    pub sketch_from: Option<SketchMark>,
    /// Where the sketches ended, once they have: what a body checked again records afterwards
    /// (see `Compiler::ide_replace_body`) comes after it and is not a sketch's.
    pub sketch_to: Option<SketchMark>,
    /// The stand-in types of sketches: anything may be done with a value of one (see
    /// `ide_sketch`).
    pub(crate) stand_ins: OwnedSet<TypeId>,
    /// The stand-in for member `name` of stand-in type `t`.
    pub(crate) stand_in_members: Contributions<(TypeId, Sym), TypeId>,
    /// Macros (and instances of polymorphic ones) that were expanded somewhere.
    pub(crate) expanded_macros: OwnedSet<ProcId>,
    /// The sketch's own instance is being made, which binds stand-ins.
    pub(crate) sketch_root: bool,
    /// A sketch is being checked: an expression that fails on a stand-in becomes one.
    pub(crate) sketching: bool,
    /// The type of each expression the current sketch checked.
    pub(crate) sketch_types: HashMap<Span, TypeId>,
    /// Each expression the current sketch began to check, failed or not.
    pub(crate) sketch_tried: HashSet<Span>,
    /// Expressions whose check failed and has not succeeded since: the recovery of an enclosing
    /// expression does not check them again (a chain of `n` failing operators would take `2^n`).
    pub(crate) failed_exprs: HashMap<Span, Owner>,
    /// Instances a sketch made with stand-ins for a call's types: only their signatures are
    /// needed, so their bodies are never checked (a body would call on, without end).
    pub(crate) sketch_signatures: OwnedSet<ProcId>,
    /// The code an `#if` on `OS` or `CPU` did not take: another target's compile has its facts.
    pub skipped: OwnedLog<Span>,
    /// Each arm of the `#if`s (header included) and branch of the `ifx`s of the recorded files,
    /// and whether any evaluation ran it.
    pub(crate) static_branches: Contributions<Span, bool>,
    /// What each checked integer or bool expression of the recorded files can evaluate to
    /// (see `reachability.rs`), for the last evaluation of it, while its body is checked (see
    /// `forget_values`).
    pub(crate) ainfo_notes: Contributions<Span, (u64, Option<super::AInfo>)>,
    /// Counts the notes in `ainfo_notes`, so the latest one is known whoever made it.
    ainfo_clock: u64,
    /// Where each local of a body being checked was assigned (see `forget_values`).
    pub(crate) assigned: Contributions<EntityId, Vec<Span>>,
    /// Locals whose address was taken, or that a macro may write.
    pub(crate) addr_taken: OwnedSet<EntityId>,
    /// How many times each procedure body (by span) was analysed for reachability, and for
    /// each run of dead code (body, run) how many of those found it dead.
    pub(crate) body_evals: Contributions<Span, u32>,
    pub(crate) dead_runs: Contributions<(Span, Span), u32>,
    /// Lint mode (`jailint`): also record the facts below.
    pub lint: bool,
    /// Successful per-instantiation semantic CFGs; absent unless lint recording is on.
    pub lifetime_bodies: HashMap<ProcId, super::lifetimes::LifetimeBody>,
    /// Relocations of immutable globals referenced by selected lifetime bodies.
    pub lifetime_globals: HashMap<crate::ir::GlobalId, Vec<crate::ir::Reloc>>,
    /// Procedure-slot initializers retained before executable global data is released.
    pub lifetime_procedure_globals: HashMap<crate::ir::GlobalId, (bool, Vec<crate::ir::Reloc>)>,
    /// What compile-time code reaches, kept before the lowered bodies it is read from are
    /// released.
    pub lifetime_reach: Option<CompileTimeReach>,
    /// The lifetime bodies holding spans of each file (`LifetimeBody::files`): the file's own,
    /// and those whose call contracts name a procedure of it.
    pub(crate) lifetime_files: HashMap<FileId, Vec<ProcId>>,
    /// Workspace trust is withheld: no compile-time code runs (`call_thunk` refuses with
    /// `DiagnosticKind::Untrusted`), so `#run` results, computed `#insert`s and build
    /// metaprograms stay unknown.
    pub untrusted: bool,
    /// Where compile-time code was refused for that reason, or ended with an unknown result
    /// (`DiagnosticKind::Unknown`).
    pub refused: OwnedLog<Span>,
    /// How many times compile-time code was asked to run after it no longer runs
    /// (`Compiler::release_lowered_code`), by whatever was being checked: a body, or a
    /// declaration or struct instance it reached for the first time.
    pub(crate) closed_calls: u64,
    /// The unit of checking that is running, which owns the facts recorded now.
    pub(crate) owner: Owner,
    /// Type of each checked expression of the recorded files, by span, as each owner checked
    /// it (`expr` folds them).
    pub(crate) exprs: Contributions<Span, IdeExprFact>,
    /// Each `cast(T) x` / `xx x` of the recorded files whose target was known, by span.
    pub(crate) casts: Contributions<Span, IdeCast>,
    /// Each operator expression of the recorded files whose chosen overload is not visible where
    /// the expression is written, only declared beside an operand's type, by the expression's
    /// span. Polymorphic bodies record once per span, whatever their instances.
    pub(crate) operator_homes: Contributions<Span, IdeOperatorHome>,
    /// Every entity a name resolved to, in any file (a macro body elsewhere can use a caller's
    /// local through a backtick name), and the variables a `using` member reached.
    pub used: OwnedSet<EntityId>,
    /// Locals declared as stand-ins after their own declaration failed to check: nothing about
    /// them is known, so a lint does not judge them.
    pub failed_locals: OwnedSet<EntityId>,
    /// Imports (scope, index into its `imports`) a name lookup found something through.
    pub used_imports: OwnedSet<(ScopeId, usize)>,
    /// The value type left of each `a.b` of the recorded files, by the span of `b` (`None`
    /// when checking it several times gave different types).
    pub(crate) receivers: Contributions<Span, Option<TypeId>>,
    /// Every value, type or module left of a `.b` of the recorded files, by the span of `b`
    /// (a polymorphic body is checked once per instance, and once with stand-in types).
    pub(crate) receiver_sets: Contributions<Span, ReceiverSet>,
    /// The struct each `Poly(args)` of the recorded files instantiated, by the span of `Poly`.
    pub(crate) instances: Contributions<Span, Option<TypeId>>,
    /// The struct each field name of the recorded files was laid out in, by the name's span
    /// (`None` when several structs share it: the instances of a polymorphic struct).
    pub(crate) fields: Contributions<Span, Option<IdeFieldSite>>,
    /// Every use of a struct field or enum member of the recorded files, as (the member's
    /// name, the name where it is declared). Declarations map to themselves.
    pub member_uses: OwnedSet<(Span, Span)>,
    /// `member_uses` by position (`member_use_at`), built on first use after they change.
    members_by_position: std::cell::RefCell<MemberIndex>,
    /// Errors of procedure bodies that failed while the program compiled, beyond the one the
    /// compile stopped at.
    pub errors: OwnedLog<Diagnostic>,
    /// The errors an audit took out of `errors` (`Compiler::ide_check_all` returns them), each
    /// with the body that made it, until that body is checked again. An error can lie outside
    /// its body (a library's compile-time code the body ran), so the body is how an edit finds
    /// the errors it takes back.
    pub(crate) audited: Vec<(ProcId, Diagnostic)>,
    /// The errors of each body's last failed attempt, until the body is lowered again: when a
    /// later attempt succeeds (what it waited for was declared since), they were provisional
    /// and are forgotten. Per owner, so retracting a body takes its record back too.
    pub(crate) provisional_errors: HashMap<ProcId, Vec<Diagnostic>>,
    /// Original lexical/syntax errors. Bodies covering them may supply editor facts,
    /// but must not be executed by compile-time code after malformed statements vanish.
    pub parse_errors: Vec<Diagnostic>,
    /// Where each enum member's name is declared.
    pub(crate) enum_decls: HashMap<(crate::types::EnumId, Sym), Span>,
    /// The types an inferred member (`.NAME`) of the recorded files was expected to have, by
    /// the name's span. Recorded whether or not the name exists, for completion.
    pub(crate) inferred_expected: HashMap<Span, Vec<TypeId>>,
}

/// An inlay hint on a `for` loop's names: the parts it says, in order, each a name (when the
/// loop does not write it) and a type. `before` puts the hint ahead of the iterated
/// expression, ending in `:`; otherwise it follows a written name.
#[derive(Clone, Debug, PartialEq)]
pub struct LoopHint {
    pub parts: Vec<(Option<&'static str>, TypeId)>,
    pub before: bool,
}

impl LoopHint {
    /// The type of a written name.
    pub(crate) fn typed(ty: TypeId) -> Self {
        LoopHint {
            parts: vec![(None, ty)],
            before: false,
        }
    }
}

/// Where a declared field lives: `field` of `declaring`, at `offset` in `owner` (a struct
/// that includes `declaring` as an anonymous `struct { ... }` member, or `declaring` itself).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdeFieldSite {
    pub owner: StructId,
    pub declaring: StructId,
    /// Index into the fields of `declaring`.
    pub field: usize,
    pub offset: u64,
}

/// Memory layout for a hover, from the compiler's own layout: a type's size and alignment
/// (with `padding` the bytes no field covers), or a field's offset, size and alignment (with
/// `padding` the bytes skipped before it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdeLayout {
    pub offset: Option<u64>,
    pub size: u64,
    pub align: u64,
    pub padding: u64,
}

/// A hover: the span it covers, a declaration-like description and the layout, if any.
#[derive(Clone, Debug)]
pub struct IdeHover {
    pub span: Span,
    pub text: String,
    pub layout: Option<IdeLayout>,
}

/// What checking one expression gave. A span checked several times (polymorphic instances,
/// overload trials) with different types is `conflicting`.
#[derive(Clone, Copy, Debug)]
pub struct IdeExprFact {
    pub ty: TypeId,
    /// A compile-time constant (a literal, a named constant, a constant expression).
    pub constant: bool,
    pub conflicting: bool,
}

/// A cast and the types on both sides.
#[derive(Clone, Copy, Debug)]
pub struct IdeCast {
    pub target: TypeId,
    pub from: TypeId,
    /// The operand was a compile-time constant.
    pub from_constant: bool,
    pub conflicting: bool,
}

/// An operator expression whose overload only operator syntax finds: it is declared beside an
/// operand's type, not visible where the expression is written.
#[derive(Clone, Debug)]
pub struct IdeOperatorHome {
    /// The operator as written after `operator`, such as `+` or `[]`.
    pub operator: Sym,
    /// How many parameters the overload takes.
    pub arity: usize,
    /// What reaches the overload by name: a namespaced import of the expression's scope that
    /// declares it, else the module that declares it.
    pub module: String,
}

impl IdeFacts {
    /// What checking the expression at `span` gave, over every owner that checked it: the first's
    /// type, `conflicting` when two checks disagreed.
    pub fn expr(&self, span: Span) -> Option<IdeExprFact> {
        let mut all = self.exprs.contributions(&span).copied();
        let mut fact = all.next()?;

        for next in all {
            fact.conflicting |=
                next.conflicting || next.ty != fact.ty || next.constant != fact.constant;
        }

        Some(fact)
    }

    /// The spans of the expressions checked.
    pub fn expr_spans(&self) -> impl Iterator<Item = Span> + '_ {
        self.exprs.keys().copied()
    }

    /// The value type left of the `.b` whose `b` is at `span`: `Some(None)` when checks of it
    /// gave different types, `None` when nothing was recorded.
    pub fn receiver(&self, span: Span) -> Option<Option<TypeId>> {
        agreed(self.receivers.contributions(&span).copied())
    }

    /// The value type left of the `.b` at `span`, when it was recorded and every check agreed.
    pub fn receiver_type(&self, span: Span) -> Option<TypeId> {
        self.receiver(span).flatten()
    }

    /// The spans of the member names that have a receiver recorded.
    pub fn receiver_spans(&self) -> impl Iterator<Item = Span> + '_ {
        self.receivers.keys().copied()
    }

    /// Every value, type or module left of the `.b` at `span`, over all owners, without
    /// repeats, in the order they were first seen.
    pub fn receiver_set(&self, span: Span) -> Option<Vec<IdeReceiver>> {
        let mut all: Option<Vec<IdeReceiver>> = None;
        let mut seen: HashSet<IdeReceiver> = HashSet::default();

        for set in self.receiver_sets.contributions(&span) {
            let all = all.get_or_insert_with(Vec::new);

            for &r in &set.list {
                if seen.insert(r) {
                    all.push(r);
                }
            }
        }

        all
    }

    /// The receivers of the member name starting at `offset` of `file`.
    pub fn receiver_set_at(&self, file: FileId, offset: u32) -> Option<Vec<IdeReceiver>> {
        let span = self
            .receiver_sets
            .keys()
            .find(|s| s.file == file && s.start == offset)?;

        self.receiver_set(*span)
    }

    /// Records that the running owner saw `receiver` left of the `.b` at `span`.
    pub(crate) fn note_receiver_set(&mut self, span: Span, receiver: IdeReceiver) {
        self.receiver_sets
            .record(self.owner, span, ReceiverSet::of(receiver), |seen, new| {
                seen.add(new.list[0]);
            });
    }

    /// Records that the running owner saw a value of type `ty` left of the `.b` at `span`.
    pub(crate) fn note_receiver(&mut self, span: Span, ty: TypeId) {
        self.receivers.record(self.owner, span, Some(ty), |t, new| {
            if *t != new {
                *t = None;
            }
        });
    }

    /// Where the field named at `span` was laid out: `Some(None)` when several structs share
    /// the name (the instances of a polymorphic struct), `None` when nothing was recorded.
    pub fn field(&self, span: Span) -> Option<Option<IdeFieldSite>> {
        agreed(self.fields.contributions(&span).copied())
    }

    /// Every field name with a layout recorded, and where.
    pub fn field_sites(&self) -> impl Iterator<Item = (Span, Option<IdeFieldSite>)> + '_ {
        self.fields
            .keys()
            .filter_map(|&s| self.field(s).map(|site| (s, site)))
    }

    /// Records that the running owner laid the field named at `span` out at `site`.
    pub(crate) fn note_field(&mut self, span: Span, site: Option<IdeFieldSite>) {
        self.fields.record(self.owner, span, site, |old, new| {
            if *old != new {
                *old = None;
            }
        });
    }

    /// The struct the `Poly(args)` whose `Poly` is at `span` made: `Some(None)` when checks
    /// made different ones, `None` when nothing was recorded.
    pub fn instance(&self, span: Span) -> Option<Option<TypeId>> {
        agreed(self.instances.contributions(&span).copied())
    }

    /// The spans of the polymorphic struct names that were instantiated.
    pub fn instance_spans(&self) -> impl Iterator<Item = Span> + '_ {
        self.instances.keys().copied()
    }

    /// Records that the running owner made the struct `t` from `Poly(args)` at `span`.
    pub(crate) fn note_instance(&mut self, span: Span, t: TypeId) {
        self.instances
            .record(self.owner, span, Some(t), |old, new| {
                if *old != new {
                    *old = None;
                }
            });
    }

    /// The procedure the direct call at `span` resolved to, when every check of it agreed.
    pub fn callee(&self, span: Span) -> Option<ProcId> {
        agreed(self.callees.contributions(&span).copied()).flatten()
    }

    /// Every call span with a callee recorded, and the one procedure checks agreed on.
    pub fn callee_sites(&self) -> impl Iterator<Item = (Span, Option<ProcId>)> + '_ {
        self.callees
            .keys()
            .filter_map(|&s| agreed(self.callees.contributions(&s).copied()).map(|p| (s, p)))
    }

    /// Records that the running owner resolved the call at `span` to `chosen`.
    pub(crate) fn note_callee(&mut self, span: Span, chosen: ProcId) {
        self.callees
            .record(self.owner, span, Some(chosen), |old, new| {
                if *old != new {
                    *old = None;
                }
            });
    }

    /// The procedures the custom iteration keyword at `span` expanded through, over every owner:
    /// `Some(None)` when any selection was ambiguous, `None` when nothing was recorded.
    pub fn for_expansion(&self, span: Span) -> Option<Option<Vec<ProcId>>> {
        let mut procs: Vec<ProcId> = Vec::new();
        let mut any = false;

        for selection in self.for_expansions.contributions(&span) {
            any = true;

            let Some(chosen) = selection else {
                return Some(None);
            };

            for p in chosen {
                if !procs.contains(p) {
                    procs.push(*p);
                }
            }
        }

        any.then_some(Some(procs))
    }

    /// Every keyword with a selection recorded.
    pub fn for_expansion_sites(&self) -> impl Iterator<Item = (Span, Option<Vec<ProcId>>)> + '_ {
        self.for_expansions
            .keys()
            .filter_map(|&s| self.for_expansion(s).map(|p| (s, p)))
    }

    /// Records that the running owner expanded the keyword at `span` through `chosen`, or could
    /// not tell which (`ambiguous`).
    pub(crate) fn note_for_expansion(&mut self, span: Span, chosen: ProcId, ambiguous: bool) {
        let first = (!ambiguous).then(|| vec![chosen]);

        self.for_expansions
            .record(self.owner, span, first, |old, _| {
                if ambiguous {
                    *old = None;
                } else if let Some(procs) = old
                    && !procs.contains(&chosen)
                {
                    procs.push(chosen);
                }
            });
    }

    /// The loop hint at `span`: `Some(None)` when its checks disagreed, `None` when nothing
    /// was recorded.
    pub fn loop_hint(&self, span: Span) -> Option<Option<LoopHint>> {
        agreed(self.loop_hints.contributions(&span).cloned())
    }

    /// Every loop hint recorded, by the zero-width span where it goes.
    pub fn loop_hint_sites(&self) -> impl Iterator<Item = (Span, Option<LoopHint>)> + '_ {
        self.loop_hints
            .keys()
            .filter_map(|&s| self.loop_hint(s).map(|n| (s, n)))
    }

    /// Records that the running owner saw the loop hint `hint` belong at `span`.
    pub(crate) fn note_loop_hint(&mut self, span: Span, hint: LoopHint) {
        self.loop_hints
            .record(self.owner, span, Some(hint), |old, new| {
                if *old != new {
                    *old = None;
                }
            });
    }

    /// What the integer or bool expression at `span` can evaluate to: the latest evaluation of
    /// it by any owner, none when that one could not tell.
    pub(crate) fn ainfo(&self, span: Span) -> Option<super::AInfo> {
        self.ainfo_notes
            .contributions(&span)
            .max_by_key(|(at, _)| *at)
            .and_then(|(_, info)| *info)
    }

    /// Records that the running owner evaluated the expression at `span` to `info` (`None`: it
    /// could not), replacing what it and the other owners noted before.
    pub(crate) fn note_ainfo(&mut self, span: Span, info: Option<super::AInfo>) {
        self.ainfo_clock += 1;
        self.ainfo_notes
            .record(self.owner, span, (self.ainfo_clock, info), |old, new| {
                *old = new;
            });
    }

    /// Drops what `owner` noted of the values of its expressions and where it assigned its
    /// locals: only its own check reads them (the children of an expression being noted, and
    /// `Compiler::warn_unreachable` at the end of a body), so a body's are kept only while it
    /// is checked.
    pub(crate) fn forget_values(&mut self, owner: Owner) {
        self.ainfo_notes.retract(owner);
        self.assigned.retract(owner);
    }

    /// Where `local` was assigned, over every owner.
    pub(crate) fn assigned_writes(&self, local: EntityId) -> impl Iterator<Item = Span> + '_ {
        self.assigned
            .contributions(&local)
            .flat_map(|spans| spans.iter().copied())
    }

    /// Records that the running owner assigned `local` at `span`.
    pub(crate) fn note_assigned(&mut self, local: EntityId, span: Span) {
        self.assigned
            .record(self.owner, local, vec![span], |spans, new| {
                spans.extend(new);
            });
    }

    /// Whether any evaluation ran the branch at `span`, when one was recorded.
    pub fn branch_ran(&self, span: Span) -> Option<bool> {
        let mut seen = self.static_branches.contributions(&span).peekable();

        seen.peek()?;
        Some(seen.any(|&ran| ran))
    }

    /// Every branch with an evaluation, and whether any ran it.
    pub fn branch_sites(&self) -> impl Iterator<Item = (Span, bool)> + '_ {
        self.static_branches
            .keys()
            .filter_map(|&s| self.branch_ran(s).map(|ran| (s, ran)))
    }

    /// Records that the running owner's evaluation of the branch at `span` did (`ran`) or did
    /// not run it.
    pub(crate) fn note_branch(&mut self, span: Span, ran: bool) {
        self.static_branches
            .record(self.owner, span, ran, |old, new| *old |= new);
    }

    /// How many times the body at `body` was analysed for reachability, over every owner.
    pub fn evals_of(&self, body: Span) -> Option<u32> {
        let mut seen = self.body_evals.contributions(&body).peekable();

        seen.peek()?;
        Some(seen.sum())
    }

    /// Every body analysed, and how many times.
    pub fn eval_sites(&self) -> impl Iterator<Item = (Span, u32)> + '_ {
        self.body_evals
            .keys()
            .filter_map(|&b| self.evals_of(b).map(|n| (b, n)))
    }

    /// In how many analyses of `body` the run of dead code `run` was dead.
    pub fn dead_count(&self, body: Span, run: Span) -> u32 {
        self.dead_runs.contributions(&(body, run)).sum()
    }

    /// Every (body, run) found dead, and in how many analyses.
    pub fn dead_run_sites(&self) -> impl Iterator<Item = ((Span, Span), u32)> + '_ {
        self.dead_runs
            .keys()
            .map(|&key| (key, self.dead_count(key.0, key.1)))
    }

    /// Records that the running owner's analysis of `body` found `dead` runs dead, and
    /// analysed it once.
    pub(crate) fn note_body_walk(&mut self, body: Span, dead: &[Span]) {
        self.body_evals
            .record(self.owner, body, 1, |old, new| *old += new);

        for &run in dead {
            self.dead_runs
                .record(self.owner, (body, run), 1, |old, new| *old += new);
        }
    }

    /// A run of dead code the rest of the analyses missed (the code after a call that never
    /// returns): it counts as dead in all `evals` analyses of its body.
    pub(crate) fn note_dead_in_all(&mut self, body: Span, run: Span, evals: u32) {
        let missing = evals.saturating_sub(self.dead_count(body, run));

        if missing > 0 {
            self.dead_runs
                .record(self.owner, (body, run), missing, |old, new| *old += new);
        }
    }

    /// The constant the type name at `span` resolved to: the latest owner's (a sketch's
    /// stand-in is declared at the parameter of the polymorph it sketched).
    pub fn type_name(&self, span: Span) -> Option<EntityId> {
        self.type_names.contributions(&span).last().copied()
    }

    /// Records that the running owner resolved the type name at `span` to `entity`.
    pub(crate) fn note_type_name(&mut self, span: Span, entity: EntityId) {
        self.type_names
            .record(self.owner, span, entity, |old, new| *old = new);
    }

    /// The type of the `#run` at `span` that checked but failed when run.
    pub fn failed_run(&self, span: Span) -> Option<TypeId> {
        self.failed_runs.contributions(&span).last().copied()
    }

    /// Every failed `#run` with its type.
    pub fn failed_run_sites(&self) -> impl Iterator<Item = (Span, TypeId)> + '_ {
        self.failed_runs
            .keys()
            .filter_map(|&s| self.failed_run(s).map(|t| (s, t)))
    }

    /// The `#insert` whose text was read for the operand at `site`: the span from the directive
    /// and the whole text.
    pub fn insert_source(&self, site: Span) -> Option<&(Span, String)> {
        self.insert_sources.contributions(&site).next()
    }

    /// Every `#insert` with its text, in no order.
    pub fn insert_source_list(&self) -> impl Iterator<Item = (Span, &(Span, String))> + '_ {
        self.insert_sources
            .keys()
            .filter_map(|&s| self.insert_source(s).map(|v| (s, v)))
    }

    /// The stand-in type for member `name` of stand-in `base`, when a sketch made one.
    pub(crate) fn stand_in_member(&self, base: TypeId, name: Sym) -> Option<TypeId> {
        self.stand_in_members
            .contributions(&(base, name))
            .next()
            .copied()
    }

    /// The running owner made or used stand-in `t` for member `name` of `base`.
    pub(crate) fn note_stand_in_member(&mut self, base: TypeId, name: Sym, t: TypeId) {
        self.stand_in_members
            .record(self.owner, (base, name), t, |_, _| {});
        self.stand_ins.insert(self.owner, t);
    }

    /// The literals read for `@Interpolates` holes, once each, in the order they were first read.
    pub fn interpolations(&self) -> Vec<crate::ide::meta::IdeInterpolation> {
        let mut seen: Vec<crate::ide::meta::IdeInterpolation> = Vec::new();

        for fact in &self.interpolation_notes {
            if !seen.contains(fact) {
                seen.push(*fact);
            }
        }

        seen
    }

    /// The compile-time code that read notes, once for each note and place, in the order they
    /// were found.
    pub fn note_readers(&self) -> impl Iterator<Item = &crate::ide::note_readers::NoteReader> {
        let mut keys = HashSet::default();

        self.note_reader_notes
            .iter()
            .filter(move |r| keys.insert(r.key()))
    }

    /// The cast at `span`: the first owner's types, `conflicting` when two checks disagreed.
    pub fn cast(&self, span: Span) -> Option<IdeCast> {
        let mut all = self.casts.contributions(&span).copied();
        let mut cast = all.next()?;

        for next in all {
            cast.conflicting |= next.conflicting
                || next.target != cast.target
                || next.from != cast.from
                || next.from_constant != cast.from_constant;
        }

        Some(cast)
    }

    /// The operator expression at `span`, when its overload was found only beside an operand's type.
    pub fn operator_home(&self, span: Span) -> Option<&IdeOperatorHome> {
        self.operator_homes.contributions(&span).next()
    }

    /// The spans of the operator expressions recorded by `operator_home`.
    pub fn operator_home_spans(&self) -> impl Iterator<Item = Span> + '_ {
        self.operator_homes.keys().copied()
    }

    /// The spans of the casts checked.
    pub fn cast_spans(&self) -> impl Iterator<Item = Span> + '_ {
        self.casts.keys().copied()
    }

    /// Records that the running owner checked the expression at `span` to `ty`.
    pub(crate) fn note_expr(&mut self, span: Span, ty: TypeId, constant: bool) {
        self.exprs.record(
            self.owner,
            span,
            IdeExprFact {
                ty,
                constant,
                conflicting: false,
            },
            |f, new| f.conflicting |= f.ty != new.ty || f.constant != new.constant,
        );
    }

    /// The calls recorded, one per span: the first owner's, in the order checking reached them,
    /// and no more than `MAX_CALLS` spans.
    pub fn calls(&self) -> impl Iterator<Item = &crate::ide::meta::IdeCall> {
        let visible = self.visible_calls.get_or_init(|| {
            let mut seen = HashSet::default();

            (0..self.calls.len() as u32)
                .filter(|&i| seen.insert(self.calls[i as usize].span))
                .take(crate::ide::meta::MAX_CALLS)
                .collect()
        });

        visible.iter().map(|&i| &self.calls[i as usize])
    }

    /// The calls of `calls()` in `file` that touch `within` (byte offsets), reading only the
    /// stretches of `calls` there: every call at a span is in such a stretch, so the first of
    /// each span is found as `calls()` finds it.
    pub fn calls_within(
        &self,
        file: FileId,
        within: std::ops::Range<u32>,
    ) -> impl Iterator<Item = &crate::ide::meta::IdeCall> {
        let mut seen = HashSet::default();

        self.calls.within(file, within.clone()).filter(move |c| {
            c.span.file == file
                && c.span.start <= within.end
                && within.start <= c.span.end
                && seen.insert(c.span)
        })
    }

    /// Records a call for the running owner, unless it already has one at that span or
    /// `MAX_CALLS` other spans are held.
    pub(crate) fn record_call(&mut self, call: crate::ide::meta::IdeCall) {
        let span = call.span;

        if self.call_spans.len() >= crate::ide::meta::MAX_CALLS && !self.call_spans.contains(&span)
            || self.call_spans.noted_by(self.owner, &span)
        {
            return;
        }

        self.call_spans.insert(self.owner, span);
        self.calls.push(self.owner, call);
        self.visible_calls.take();
    }

    /// Records `r` for the running owner.
    pub(crate) fn push_ref(&mut self, r: IdeRef) {
        self.refs.push(self.owner, r);
    }

    /// Takes the errors out of `errors` for an audit to return, remembering those of bodies
    /// (`audited`).
    pub(crate) fn take_errors(&mut self) -> Vec<Diagnostic> {
        self.errors
            .take_all()
            .into_iter()
            .map(|(owner, error)| {
                if let Owner::Body(id) = owner {
                    self.audited.push((id, error.clone()));
                }

                error
            })
            .collect()
    }

    /// Takes back everything `owner` recorded, so it can be checked again.
    pub fn retract(&mut self, owner: Owner) {
        self.exprs.retract(owner);
        self.casts.retract(owner);
        self.operator_homes.retract(owner);
        self.receivers.retract(owner);
        self.fields.retract(owner);
        self.callees.retract(owner);
        self.passed.retract(owner);
        self.ainfo_notes.retract(owner);
        self.assigned.retract(owner);
        self.addr_taken.retract(owner);
        self.used.retract(owner);
        self.failed_locals.retract(owner);
        self.used_imports.retract(owner);
        self.expanded_macros.retract(owner);
        self.macro_returners.retract(owner);
        self.selected_polymorphs.retract(owner);
        self.needed_bodies.retract(owner);
        self.lookups.retract(owner);
        self.errors.retract(owner);
        self.expansion_notes.retract(owner);
        self.interpolation_notes.retract(owner);
        self.note_reader_notes.retract(owner);
        self.type_names.retract(owner);
        self.param_names.retract(owner);
        self.failed_runs.retract(owner);
        self.skipped.retract(owner);
        self.scopes.retract(owner);
        self.refused.retract(owner);
        self.insert_sources.retract(owner);
        self.stand_ins.retract(owner);
        self.stand_in_members.retract(owner);
        self.sketch_signatures.retract(owner);
        self.static_branches.retract(owner);
        self.body_evals.retract(owner);
        self.dead_runs.retract(owner);
        self.failed_exprs.retain(|_, by| *by != owner);

        if let Owner::Body(id) = owner {
            self.audited.retain(|(by, _)| *by != id);
            self.provisional_errors.remove(&id);
            self.forget_lifetime_body(id);
        }

        if self.member_uses.has(owner) {
            self.member_uses.retract(owner);
            *self.members_by_position.get_mut() = MemberIndex::default();
        }

        self.for_expansions.retract(owner);
        self.loop_hints.retract(owner);
        self.instances.retract(owner);
        self.receiver_sets.retract(owner);

        if self.refs.has(owner) {
            // The sketches' references stay where they are among the others.
            for mark in [&mut self.sketch_from, &mut self.sketch_to]
                .into_iter()
                .flatten()
            {
                mark.refs -= self.refs.count_before(owner, mark.refs);
            }

            self.refs.retract(owner);
        }

        if self.calls.has(owner) {
            self.calls.retract(owner);
            self.call_spans.retract(owner);
            self.visible_calls.take();
        }
    }

    /// Move every span of the file `r` rebases to the file's text now (see
    /// `Compiler::ide_rebase_file`); the indexes built from spans start over. The facts of the
    /// other files are not read, but for the diagnostics, whose notes can name any file, and
    /// the readers of notes, which have no place (`log_all`). `assigned` holds nothing here:
    /// it is kept only while a body is checked (`forget_values`).
    pub(crate) fn rebase(&mut self, r: &mut super::rebase::Rebase<'_>) {
        use super::rebase::{Rebase, Respan, rekey_fact, rekey_map, rekey_set};

        fn log<T: Respan + Located>(log: &mut OwnedLog<T>, r: &mut Rebase<'_>) {
            log.rewrite(r, Rebase::takes, |r, item| item.respan(r));
        }

        fn log_all<T: Respan + Located>(log: &mut OwnedLog<T>, r: &mut Rebase<'_>) {
            log.rewrite(r, |_, _| true, |r, item| item.respan(r));
        }

        fn by_span<K: Respan + Keyed, V: Respan>(c: &mut Contributions<K, V>, r: &mut Rebase<'_>) {
            c.respan(r, Rebase::takes, rekey_fact, |r, v| v.respan(r));
        }

        fn set<T: Respan + Keyed>(s: &mut OwnedSet<T>, r: &mut Rebase<'_>) {
            s.respan(r, Rebase::takes, rekey_fact);
        }

        rekey_map(&mut self.missing_modules, r, |m, r| m.error.respan(r));
        rekey_map(&mut self.filter_targets, r, |_, _| {});
        log(&mut self.refs, r);
        log(&mut self.scopes, r);
        by_span(&mut self.expansion_notes, r);
        by_span(&mut self.insert_sources, r);
        log(&mut self.calls, r);
        set(&mut self.call_spans, r);
        self.visible_calls.take();
        log(&mut self.interpolation_notes, r);
        log_all(&mut self.note_reader_notes, r);
        by_span(&mut self.callees, r);
        by_span(&mut self.passed, r);
        self.polymorph_summaries.respan(r);
        by_span(&mut self.for_expansions, r);
        by_span(&mut self.loop_hints, r);
        self.last_entity = None;
        by_span(&mut self.failed_runs, r);
        by_span(&mut self.type_names, r);
        set(&mut self.param_names, r);
        rekey_map(&mut self.sketch_types, r, |_, _| {});
        rekey_set(&mut self.sketch_tried, r);
        rekey_map(&mut self.failed_exprs, r, |_, _| {});
        log(&mut self.skipped, r);
        by_span(&mut self.static_branches, r);
        by_span(&mut self.ainfo_notes, r);
        by_span(&mut self.body_evals, r);
        by_span(&mut self.dead_runs, r);

        for id in self.lifetime_bodies_holding(|f| r.takes(Some(f))) {
            if let Some(body) = self.lifetime_bodies.get_mut(&id) {
                body.respan(r);
            }
        }

        let file = r.file();
        let moved: Vec<ProcId> = self
            .lifetime_files
            .extract_if(|f, _| *f != file && r.is_of(*f) && !r.probing())
            .flat_map(|(_, ids)| ids)
            .collect();

        if !moved.is_empty() {
            let ids = self.lifetime_files.entry(file).or_default();

            for id in moved {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }

        log(&mut self.refused, r);
        by_span(&mut self.exprs, r);
        by_span(&mut self.casts, r);
        by_span(&mut self.operator_homes, r);
        by_span(&mut self.receivers, r);
        by_span(&mut self.receiver_sets, r);
        by_span(&mut self.instances, r);
        by_span(&mut self.fields, r);
        set(&mut self.member_uses, r);
        *self.members_by_position.get_mut() = MemberIndex::default();
        log_all(&mut self.errors, r);

        for errors in self.provisional_errors.values_mut() {
            errors.respan(r);
        }

        for (_, error) in &mut self.audited {
            error.respan(r);
        }

        self.parse_errors.respan(r);

        for span in self.enum_decls.values_mut() {
            span.respan(r);
        }

        rekey_map(&mut self.inferred_expected, r, |_, _| {});
    }

    /// Successful records for one source file, without scanning all imported instances.
    pub fn lifetime_bodies_in(
        &self,
        file: FileId,
    ) -> impl Iterator<Item = &super::lifetimes::LifetimeBody> {
        self.lifetime_files
            .get(&file)
            .into_iter()
            .flatten()
            .filter_map(|id| self.lifetime_bodies.get(id))
            .filter(move |body| body.syntax.header.span.file == file)
    }

    /// The lifetime bodies holding spans of a file `take` takes, each once.
    pub(crate) fn lifetime_bodies_holding(&self, take: impl Fn(FileId) -> bool) -> Vec<ProcId> {
        let mut ids: Vec<ProcId> = self
            .lifetime_files
            .iter()
            .filter(|(file, _)| take(**file))
            .flat_map(|(_, ids)| ids.iter().copied())
            .collect();

        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// Records `body`, in place of any the procedure had.
    pub(crate) fn keep_lifetime_body(&mut self, body: super::lifetimes::LifetimeBody) {
        let id = body.procedure;

        self.forget_lifetime_body(id);

        for &file in &body.files {
            self.lifetime_files.entry(file).or_default().push(id);
        }

        self.lifetime_bodies.insert(id, body);
    }

    /// Forgets the lifetime body of `id`.
    pub(crate) fn forget_lifetime_body(&mut self, id: ProcId) {
        if let Some(body) = self.lifetime_bodies.remove(&id) {
            for file in &body.files {
                if let Some(ids) = self.lifetime_files.get_mut(file) {
                    ids.retain(|p| *p != id);
                }
            }
        }
    }

    /// Whether `r` (one of `refs`) was recorded by a sketch, with stand-in types.
    pub fn sketched(&self, r: &IdeRef) -> bool {
        self.sketch_from.as_ref().is_some_and(|from| {
            let to = self.sketch_to.map_or(self.refs.len(), |to| to.refs);

            self.refs
                .get(from.refs..to)
                .is_some_and(|tail| tail.as_ptr_range().contains(&std::ptr::from_ref(r)))
        })
    }

    /// The references whose span holds `offset` in `file`, in the order they were recorded.
    pub fn refs_at(&self, file: FileId, offset: u32) -> Vec<&IdeRef> {
        self.refs
            .within(file, offset..offset)
            .filter(|r| r.span.file == file && r.span.start <= offset && offset <= r.span.end)
            .collect()
    }

    /// Also record `files` (open documents), whichever folder they are in.
    #[must_use]
    pub fn with_files(mut self, files: Vec<PathBuf>) -> Self {
        self.files = files;
        self
    }

    /// Release selected lifetime bodies and their file index together, retaining other facts.
    /// This also permits measuring their incremental retained allocation separately.
    pub fn clear_lifetimes(&mut self) {
        self.lifetime_bodies = HashMap::default();
        self.lifetime_globals = HashMap::default();
        self.lifetime_procedure_globals = HashMap::default();
        self.lifetime_reach = None;
        self.lifetime_files = HashMap::default();
    }

    /// Creates empty facts that record the sources under `roots`.
    pub fn new(roots: Vec<IdeRoot>) -> Self {
        let mut facts = Self::default();

        for root in roots {
            match root {
                IdeRoot::Under(path) => {
                    facts.under.insert(path);
                }
                IdeRoot::Virtual => facts.virtual_root = true,
            }
        }

        facts
    }

    /// Creates empty facts that record every source file on disk except those under `folder`
    /// (the standard library, for the references a program makes to it).
    pub fn outside(folder: impl Into<PathBuf>) -> Self {
        Self {
            outside: Some(folder.into()),
            ..Self::default()
        }
    }
}

/// One identifier in the source and what it names.
#[derive(Clone, Debug)]
pub struct IdeRef {
    pub span: Span,
    pub what: IdeWhat,
    pub ty: TypeId,
    /// The name of a declaration (not a use).
    pub decl: bool,
    /// For a use of a constant written `X :: Y;`: the constant `X`. `what` is what it stands
    /// for (the procedures, the type), which signatures and inlay hints read; the name itself
    /// is `X`, which definition, references and rename follow.
    pub alias: Option<EntityId>,
}

/// What an `IdeRef` names.
#[derive(Clone, Debug)]
pub enum IdeWhat {
    Entity(EntityId),
    Member(Sym),
    Type(TypeId),
    Procs(Vec<ProcId>),
    Module(ModuleId),
}

/// What kind of thing an `IdeName` is, for completion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdeKind {
    Variable,
    Constant,
    Function,
    Type,
    Module,
    Field,
    EnumMember,
}

/// A name visible at a point, for completion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdeName {
    pub name: String,
    pub kind: IdeKind,
    pub detail: String,
    /// Where the name is declared (`Span::NONE` for builtins): doc comments are read from there.
    pub decl: Span,
    /// Where the docs are read from when that is not `decl`: what an alias without docs of its
    /// own names (`Compiler::ide_doc_site`).
    pub docs: Option<Span>,
    /// How a procedure is called, for completion to insert the call.
    pub call: Option<IdeCall>,
    /// The type of the value the name stands for, when it is a value whose type is known.
    pub ty: Option<TypeId>,
    /// The declaration carries `#deprecated`: completion marks it (`tags: [1]`).
    pub deprecated: bool,
    /// Offered, but not for every receiver the member name was checked with (a name only some
    /// call sites of a macro declare): completion lists it after the rest, or for a `Scope` value
    /// after the names every call site declares at the same nearness.
    pub partial: bool,
    /// How near the scope that declares a name of a `Scope` value is, smaller first: blocks
    /// from the innermost out, parameters, file names, imports. `0` when names are not ranked
    /// by it.
    pub near: u16,
}

/// The parameters of a procedure (every overload of a name) as far as inserting a call needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdeCall {
    /// No overload takes a parameter.
    pub parameterless: bool,
    /// The names of the leading parameters a call must pass (those before the first one with a
    /// default value or `..` variadic), for one procedure; `None` when the name is overloaded
    /// or its parameters are not known.
    pub required: Option<Vec<String>>,
}

impl IdeCall {
    /// A procedure whose parameters are not known (a builtin).
    pub fn unknown() -> Self {
        Self {
            parameterless: false,
            required: None,
        }
    }

    /// The call shape of a name that is both `self` and `other` (overloads).
    #[must_use]
    pub fn overloaded(&self, other: &Self) -> Self {
        Self {
            parameterless: self.parameterless && other.parameterless,
            required: None,
        }
    }

    /// Describes a call of the procedure with `headers`; `required` is known only for a single header.
    pub fn of_headers<'a>(headers: impl IntoIterator<Item = &'a ast::ProcHeader>) -> Self {
        let headers: Vec<&ast::ProcHeader> = headers.into_iter().collect();
        let required = match headers.as_slice() {
            [one] => Some(
                one.params
                    .iter()
                    .take_while(|p| p.default.is_none() && !p.variadic)
                    .map(|p| {
                        p.name
                            .as_ref()
                            .map_or_else(|| "arg".to_owned(), |n| n.name.as_str().to_owned())
                    })
                    .collect(),
            ),
            _ => None,
        };

        Self {
            parameterless: headers.iter().all(|h| h.params.is_empty()),
            required,
        }
    }
}

/// The receivers one owner saw left of a member name, in the order first seen, without repeats.
/// A macro called from many places records one per call site, so membership is a hash lookup.
#[derive(Clone, Debug, Default)]
pub(crate) struct ReceiverSet {
    list: Vec<IdeReceiver>,
    seen: HashSet<IdeReceiver>,
}

impl ReceiverSet {
    fn of(receiver: IdeReceiver) -> Self {
        let mut set = Self::default();

        set.add(receiver);
        set
    }

    fn add(&mut self, receiver: IdeReceiver) {
        if self.seen.insert(receiver) {
            self.list.push(receiver);
        }
    }
}

/// What `a.b.` refers to, for member completion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IdeReceiver {
    Value(TypeId),
    Type(TypeId),
    Module(ModuleId),
    /// A `Scope` value: `scope.name` looks `name` up as if written in that scope, among the
    /// locals that existed when the name was checked (entities numbered below the `u32`, the
    /// order the checker declared them in).
    Scope(ScopeId, u32),
}


pub(super) type IdeMissingModuleEpoch = (usize, usize, usize, usize, u64);

pub(super) struct IdeMissingModule {
    pub(super) epoch: IdeMissingModuleEpoch,
    pub(super) wanted: String,
    pub(super) dir: PathBuf,
    pub(super) import_paths: Vec<PathBuf>,
    pub(super) preload: Option<PathBuf>,
    pub(super) error: Box<Diagnostic>,
}

/// The same thing named (a polymorphic body checked again for another instance may not be).
pub(super) fn same_what(a: &IdeWhat, b: &IdeWhat) -> bool {
    match (a, b) {
        (IdeWhat::Entity(x), IdeWhat::Entity(y)) => x == y,
        (IdeWhat::Member(x), IdeWhat::Member(y)) => x == y,
        (IdeWhat::Type(x), IdeWhat::Type(y)) => x == y,
        (IdeWhat::Procs(x), IdeWhat::Procs(y)) => x == y,
        (IdeWhat::Module(x), IdeWhat::Module(y)) => x == y,
        _ => false,
    }
}

/// What the checks of one thing agree on: `None` when there were none, `Some(None)` when two
/// gave different answers (or one did not know).
fn agreed<T: PartialEq>(mut all: impl Iterator<Item = Option<T>>) -> Option<Option<T>> {
    let mut answer = all.next()?;

    for next in all {
        if answer != next {
            answer = None;
        }
    }

    Some(answer)
}
