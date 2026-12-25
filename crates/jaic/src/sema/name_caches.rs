//! Memoised name lookups, each stamped with the `Epochs` counters it was computed under.

use std::cell::RefCell;
use std::sync::Arc;

use super::stdlib_index::StdlibView;
use super::{EntityId, ModuleId, ProcId, ScopeId, Span};
use crate::fxhash::HashMap;
use crate::intern::Sym;
use crate::source::ImportSuggestion;
use crate::target::TargetOs;

/// The `declaration_generation` an answer holds for, and the answer.
pub(in crate::sema) type ScopeHit = (u64, crate::few::Few<EntityId>);

/// What an import suggestion is looked up by.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(in crate::sema) enum DeclaringKey {
    /// A name that is not declared anywhere in reach.
    Name(String),
    /// An operator, the struct names of its operands and the modules those structs live in.
    Operator(String, Vec<String>, Vec<String>),
}

/// A cached `module_declarations` answer and the `declaration_generation` it holds for.
type ModuleNames = (u64, Arc<[EntityId]>);

/// Answers by slice. A run of calls names one large overload set again and again, so the entry
/// used last is held apart: comparing a slice with it costs far less than hashing it.
pub(in crate::sema) struct SliceMemo<E, V> {
    all: HashMap<Box<[E]>, V>,
    last: Option<(Box<[E]>, V)>,
}

impl<E, V> Default for SliceMemo<E, V> {
    fn default() -> Self {
        Self {
            all: HashMap::default(),
            last: None,
        }
    }
}

impl<E: Copy + Eq + std::hash::Hash, V: Clone> SliceMemo<E, V> {
    pub(in crate::sema) fn get(&mut self, key: &[E]) -> Option<V> {
        if let Some((last, value)) = &self.last
            && same(last, key)
        {
            return Some(value.clone());
        }

        let value = self.all.get(key)?.clone();

        self.last = Some((key.into(), value.clone()));
        Some(value)
    }

    pub(in crate::sema) fn insert(&mut self, key: &[E], value: V) {
        crate::stats::LARGE_SET_ANSWERS.bump();

        // The value held apart is the one `get` gives.
        if let Some((last, held)) = &mut self.last
            && same(last, key)
        {
            held.clone_from(&value);
        }

        self.all.insert(key.into(), value);
    }
}

/// Whether two slices are equal, a run of elements at a time: comparing them one by one, as `==`
/// does for ids, is most of what naming a large set again costs.
fn same<E: Copy + Eq>(a: &[E], b: &[E]) -> bool {
    const RUN: usize = 32;

    a.len() == b.len()
        && a.chunks(RUN).zip(b.chunks(RUN)).all(|(a, b)| {
            a.iter()
                .zip(b)
                .fold(0, |differ, (a, b)| differ | u8::from(a != b))
                == 0
        })
}

/// Memoised name lookups, each valid only for the `Epochs` counters it was computed under.
#[derive(Default)]
pub struct NameCaches {
    /// `module_declarations` answers (before `bound_entities`) and the `declaration_generation`
    /// they hold for. Only answers that no later expansion or import can change are kept.
    pub(in crate::sema) module_names: HashMap<(ModuleId, Sym), ModuleNames>,
    /// Set while computing a `module_declarations` answer that may still change.
    pub(in crate::sema) module_names_unsettled: bool,
    /// Names `module_lookup` found nothing for, with the `declaration_generation` that holds
    /// for. Only names whose `module_names` entry is settled are kept.
    pub(in crate::sema) module_misses: HashMap<(ModuleId, Sym), u64>,
    /// Scopes whose `using`s, imports and implicit modules hold nothing under a name, with
    /// the `declaration_generation` that holds for.
    pub(in crate::sema) scope_misses: HashMap<(ScopeId, Sym), u64>,
    /// What a lookup starting at a file or module scope found under a name, with the
    /// `declaration_generation` that holds for. Only answers that nothing but the namespace can change.
    pub(in crate::sema) scope_hits: HashMap<(ScopeId, Sym), ScopeHit>,
    /// Whether a declared constant is written as a number (`Compiler::written_in_decimal`),
    /// decided once: its declaration does not change, and nor do those it names.
    pub(in crate::sema) decimal_constants: HashMap<EntityId, bool>,
    /// The imports of a scope with many that a lookup has to ask (`Compiler::import_plan`), with
    /// the `declaration_generation` and import count they were made for.
    pub(in crate::sema) import_plans: HashMap<ScopeId, (u64, usize, Arc<[u32]>)>,
    /// Whether a parameter written as a bare name has the type `Code`, by procedure, the span of
    /// the type and its name. Only names that resolved to a type are kept.
    pub(in crate::sema) param_is_code: HashMap<(ProcId, Span, Sym), bool>,
    /// The procedures that the declarations of each large overload set resolve to
    /// (`Compiler::entities_operand`), by the declarations, once the set has passed its checks.
    pub(in crate::sema) set_procs: SliceMemo<EntityId, Arc<[ProcId]>>,
    /// For a name in a scope, how many of its entities, ending in which, a new procedure
    /// declared under it has been compared with (`Compiler::check_redeclared`).
    pub(in crate::sema) redeclared: RefCell<HashMap<(ScopeId, Sym), (usize, EntityId)>>,
    /// The members of each large overload set that carry an `@Interpolates` note, by the
    /// procedures of the set (`Compiler::interpolating_members`).
    pub(in crate::sema) interpolating: SliceMemo<ProcId, Arc<[ProcId]>>,
    /// What calls need to know about each large overload set (`Compiler::overload_set`), by the
    /// procedures of the set.
    pub(in crate::sema) overload_sets: SliceMemo<ProcId, Arc<super::calls::OverloadSet>>,
    /// Modules without any exported `using` member (here or re-exported), and the
    /// `declaration_generation` that holds for.
    pub(in crate::sema) using_member_free: HashMap<ModuleId, u64>,
    /// For a name no module declares for the target: the module that declares it for others,
    /// and those systems.
    pub(in crate::sema) declared_elsewhere: RefCell<HashMap<String, (String, Vec<TargetOs>)>>,
    /// The imports found for a name or an operator that nothing declares, by what was asked
    /// for. A program that misses the same one many times would read the whole standard
    /// library each time.
    pub(in crate::sema) declaring_imports: RefCell<HashMap<DeclaringKey, Vec<ImportSuggestion>>>,
    /// The standard library's index of declared names for this compile, once asked for (`None`
    /// inside when there is no standard library folder).
    pub(in crate::sema) stdlib_view: RefCell<Option<Option<Arc<StdlibView>>>>,
    /// How many names the standard library was searched for without that index.
    pub(in crate::sema) stdlib_searches: std::cell::Cell<u32>,
    /// The scopes of each struct type among the first so many scopes (`Compiler::struct_scopes_of`).
    pub(crate) struct_scopes: RefCell<(usize, HashMap<crate::types::TypeId, Vec<ScopeId>>)>,
    /// The errors made now are shown to no one (`Compiler::lower_deferred_bodies`): no imports
    /// are looked up to help with them.
    pub(in crate::sema) unseen: std::cell::Cell<bool>,
}
