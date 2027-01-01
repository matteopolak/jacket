//! The typed tree: what checking decided about the syntax it checked, kept for whoever reads the
//! program afterwards (code export, so far only for calls).
//!
//! **Units.** A tree belongs to something that is checked as itself: a procedure instance's body,
//! the constants and defaults of a scope, or a quoted `Code` value ([`Unit`]). Two instances of
//! a polymorphic procedure are two units, so what one of them calls never shows up in the other.
//! A default is checked at every call that leaves it out, always in the callee's signature scope,
//! which is the callee instance's own: its facts belong there, not to the callers.
//!
//! **Frames.** One piece of syntax can be checked several times within a unit: a macro or an
//! `#insert` expanded twice. Each expansion is a frame of its own. A macro call's frame hangs off
//! the call ([`TypedCall::expansion`]).
//!
//! **Nodes.** Within a frame a node is found by the identity its syntax carries (`AstId`), which
//! clones of the syntax keep. Nothing is keyed by source position.
//!
//! **Reading.** A reader walks the syntax with a [`Place`] and asks for each node
//! ([`TypedTrees::call`]). Syntax is not always checked in the frame of the syntax around it: a
//! `#code` argument or the body of a `for` is written here and checked where it is inserted. Such
//! a node is found in the unit's other frames, and in the procedures written inside the unit; if
//! they disagree, the one written node stands for several calls and has no single answer.
//!
//! **Lifetime.** Nothing is built unless compile-time code can ask for typed code
//! (`Compiler::typed_wanted`). A body's tree is dropped when the body fails and when it is
//! checked again, so a modified body replaces its tree.
use super::lower::FnCtx;
use super::scope::{ScopeId, ScopeKind};
use super::{Compiler, HashMap, ProcId, TypeId};
use crate::ast::AstId;
use crate::ide::Recorder;

/// Something checked as itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::sema) enum Unit {
    /// A procedure instance's body.
    Body(ProcId),
    /// The constants, defaults and `#run`s of a file, module, struct or signature scope.
    Scope(ScopeId),
    /// A quoted `Code` value.
    Code(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FrameId(u32);

/// A frame of a unit's tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sema) struct Place {
    pub unit: Unit,
    frame: FrameId,
}

impl Place {
    /// The frame a unit starts in.
    pub(in crate::sema) fn root(unit: Unit) -> Self {
        Self {
            unit,
            frame: FrameId(0),
        }
    }
}

/// What one parameter of a called procedure receives. Numbers count the arguments written at the
/// call, without the `,,` ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::sema) enum SortedArg {
    Written(u32),
    /// `..values`, passed as it is.
    Spread(u32),
    /// The values gathered for a variadic parameter.
    Varargs {
        element: TypeId,
        written: Box<[u32]>,
    },
    /// The default of the parameter with this index.
    Default(u32),
}

/// A call of a procedure known while checking.
#[derive(Clone, Debug)]
pub(in crate::sema) struct TypedCall {
    /// The overload chosen and the instance made.
    pub callee: ProcId,
    /// One entry per parameter. `None` when the arguments stay as written (C varargs, and a call
    /// whose arguments checking made up).
    pub args: Option<Box<[SortedArg]>>,
    /// The frame the macro's body was checked in.
    pub expansion: Option<Place>,
}

#[derive(Default)]
struct Frame {
    calls: HashMap<AstId, TypedCall>,
}

struct Tree {
    frames: Vec<Frame>,
    /// Procedures written inside this unit (local procedures and lambdas).
    nested: Vec<ProcId>,
}

impl Default for Tree {
    fn default() -> Self {
        Self {
            frames: vec![Frame::default()],
            nested: Vec::new(),
        }
    }
}

/// The trees of one compiler.
#[derive(Default)]
pub(in crate::sema) struct TypedTrees {
    trees: HashMap<Unit, Tree>,
}

impl TypedTrees {
    /// A new frame of `unit`, for one expansion.
    pub(in crate::sema) fn new_frame(&mut self, unit: Unit) -> Place {
        let frames = &mut self.trees.entry(unit).or_default().frames;
        let frame = FrameId(u32::try_from(frames.len()).expect("fewer frames than ids"));

        frames.push(Frame::default());
        Place {
            unit,
            frame,
        }
    }

    /// Records the call `node` checked at `place`. A check that only asks for a type (`probe`)
    /// does not replace what real checking recorded.
    pub(in crate::sema) fn record_call(
        &mut self,
        place: Place,
        node: AstId,
        call: TypedCall,
        probe: bool,
    ) {
        let calls =
            &mut self.trees.entry(place.unit).or_default().frames[place.frame.0 as usize].calls;

        if probe {
            calls.entry(node).or_insert(call);
        } else {
            calls.insert(node, call);
        }
    }

    pub(in crate::sema) fn add_nested(&mut self, unit: Unit, proc: ProcId) {
        self.trees.entry(unit).or_default().nested.push(proc);
    }

    /// Forgets `unit`'s tree.
    pub(in crate::sema) fn remove(&mut self, unit: Unit) {
        self.trees.remove(&unit);
    }

    /// The call `node` as seen from `place`, and the place it was recorded at.
    pub(in crate::sema) fn call(&self, place: Place, node: AstId) -> Option<(Place, &TypedCall)> {
        let tree = self.trees.get(&place.unit)?;

        if let Some(call) = tree
            .frames
            .get(place.frame.0 as usize)
            .and_then(|f| f.calls.get(&node))
        {
            return Some((place, call));
        }

        let mut units = vec![place.unit];
        let mut found: Option<(Place, &TypedCall)> = None;
        let mut next = 0;

        while let Some(&unit) = units.get(next) {
            next += 1;

            let Some(tree) = self.trees.get(&unit) else {
                continue;
            };

            for (at, frame) in tree.frames.iter().enumerate() {
                let Some(call) = frame.calls.get(&node) else {
                    continue;
                };

                match found {
                    Some((_, first)) if first.callee != call.callee || first.args != call.args => {
                        return None;
                    }
                    Some(_) => {}
                    None => {
                        let place = Place {
                            unit,
                            frame: FrameId(at as u32),
                        };

                        found = Some((place, call));
                    }
                }
            }

            for &proc in &tree.nested {
                let nested = Unit::Body(proc);

                if !units.contains(&nested) {
                    units.push(nested);
                }
            }
        }

        found
    }
}

impl Compiler {
    /// Whether the typed tree of what is checked now has a reader: a code tree being exported
    /// always has one, anything else only when compile-time code can ask for typed code.
    pub(in crate::sema) fn typed_wanted(&self, code: Option<usize>) -> bool {
        (code.is_some()
            || self.options.keep_expression_types()
            || self.src.sources.may_export_typed_code())
            && !self.ed.sketching()
    }

    /// Where what `f` checks in `scope` is recorded, if anything reads it.
    pub(in crate::sema) fn typed_place(&self, f: &FnCtx, scope: ScopeId) -> Option<Place> {
        if !self.typed_wanted(f.expression_code) {
            return None;
        }

        if let Some(place) = f.typed {
            return Some(place);
        }

        if let Some(code) = f.expression_code {
            return Some(Place::root(Unit::Code(code)));
        }

        if let Some(proc) = f.proc {
            return Some(Place::root(Unit::Body(proc)));
        }

        self.unit_of_scope(scope).map(Place::root)
    }

    /// The unit `scope` is part of.
    pub(in crate::sema) fn unit_of_scope(&self, scope: ScopeId) -> Option<Unit> {
        let mut at = Some(scope);

        while let Some(id) = at {
            let info = self.scope(id);

            match info.kind {
                ScopeKind::Struct(_)
                | ScopeKind::StructParams
                | ScopeKind::File
                | ScopeKind::Module
                | ScopeKind::Root => return Some(Unit::Scope(id)),
                ScopeKind::Proc if let Some(proc) = info.proc => return Some(Unit::Body(proc)),
                _ => at = info.parent,
            }
        }

        None
    }

    /// A frame for one expansion of syntax checked in `scope`.
    pub(in crate::sema) fn expansion_place(&mut self, f: &FnCtx, scope: ScopeId) -> Option<Place> {
        self.typed_place(f, scope)
            .map(|place| self.meta.typed.new_frame(place.unit))
    }

    /// Notes that the procedure `proc`, written in `scope`, is part of the body around it, whose
    /// syntax a reader walks to reach it.
    pub(in crate::sema) fn note_nested_proc(&mut self, proc: ProcId, scope: ScopeId) {
        if self.typed_wanted(None)
            && let Some(unit @ Unit::Body(_)) = self.unit_of_scope(scope)
        {
            self.meta.typed.add_nested(unit, proc);
        }
    }

    /// Runs `check` with what it records going to `place`.
    pub(in crate::sema) fn checking_at<T>(
        &mut self,
        f: &mut FnCtx,
        place: Option<Place>,
        check: impl FnOnce(&mut Self, &mut FnCtx) -> T,
    ) -> T {
        let outer = std::mem::replace(&mut f.typed, place);
        let result = check(self, f);

        f.typed = outer;
        result
    }
}
