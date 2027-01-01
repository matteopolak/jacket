//! The typed tree: what checking decided about the syntax it checked, kept for whoever reads the
//! program afterwards (code export, for calls, names and local declarations).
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
use super::code_export::Recorded;
use super::lower::{FnCtx, Operand};
use super::scope::{EntityId, ScopeId, ScopeKind};
use super::{Compiler, HashMap, ProcId, Sym, TypeId};
use crate::ast::AstId;
use crate::ide::Recorder;
use crate::types::TypeKind;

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
    /// `..values`, passed as the slice the parameter takes; `own` is what `values` is, or
    /// `void` where checking gave it no type before passing it.
    Spread {
        at: u32,
        own: TypeId,
    },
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

/// What a name, or the name after a `.`, refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sema) enum Target {
    /// Something declared with an entity: a variable, constant, procedure, module member,
    /// struct constant or enum member.
    Entity(EntityId),
    /// A field of a struct, which is declared in the struct's body.
    Field {
        owner: TypeId,
        name: Sym,
    },
}

/// A name or member access as checked. Either part can be missing: `a.count` has a type and no
/// declaration, and a call's callee is described by its [`TypedCall`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::sema) struct NameUse {
    pub target: Option<Target>,
    pub ty: Option<Recorded>,
}

/// A variable declared by a statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sema) struct Declared {
    pub ty: TypeId,
    /// `None` for one that makes no name (`_`).
    pub entity: Option<EntityId>,
}

#[derive(Default)]
struct Frame {
    calls: HashMap<AstId, TypedCall>,
    names: HashMap<AstId, NameUse>,
    /// By the declaration and the position of the name in it.
    declared: HashMap<(AstId, u32), Declared>,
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

    fn frame_mut(&mut self, place: Place) -> &mut Frame {
        &mut self.trees.entry(place.unit).or_default().frames[place.frame.0 as usize]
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
        let calls = &mut self.frame_mut(place).calls;

        if probe {
            calls.entry(node).or_insert(call);
        } else {
            calls.insert(node, call);
        }
    }

    /// Records what the name `node` refers to.
    pub(in crate::sema) fn record_target(&mut self, place: Place, node: AstId, target: Target) {
        self.frame_mut(place).names.entry(node).or_default().target = Some(target);
    }

    /// Records the type of the name or member access `node`.
    pub(in crate::sema) fn record_name_type(&mut self, place: Place, node: AstId, ty: Recorded) {
        self.frame_mut(place).names.entry(node).or_default().ty = Some(ty);
    }

    pub(in crate::sema) fn record_declared(
        &mut self,
        place: Place,
        decl: AstId,
        index: usize,
        declared: Declared,
    ) {
        let index = u32::try_from(index).expect("fewer names than ids");

        self.frame_mut(place)
            .declared
            .insert((decl, index), declared);
    }

    pub(in crate::sema) fn add_nested(&mut self, unit: Unit, proc: ProcId) {
        self.trees.entry(unit).or_default().nested.push(proc);
    }

    /// The procedures written inside `unit`.
    pub(in crate::sema) fn nested(&self, unit: Unit) -> &[ProcId] {
        self.trees.get(&unit).map_or(&[], |tree| &tree.nested)
    }

    /// Forgets `unit`'s tree.
    /// Whether checking left a tree for `unit`.
    pub(in crate::sema) fn has(&self, unit: Unit) -> bool {
        self.trees.contains_key(&unit)
    }

    pub(in crate::sema) fn remove(&mut self, unit: Unit) {
        self.trees.remove(&unit);
    }

    /// The call `node` as seen from `place`, and the place it was recorded at.
    pub(in crate::sema) fn call(&self, place: Place, node: AstId) -> Option<(Place, &TypedCall)> {
        self.find(
            place,
            |frame| frame.calls.get(&node),
            |a, b| a.callee == b.callee && a.args == b.args,
        )
    }

    /// The name or member access `node` as seen from `place`.
    pub(in crate::sema) fn name(&self, place: Place, node: AstId) -> Option<NameUse> {
        self.find(place, |frame| frame.names.get(&node), PartialEq::eq)
            .map(|(_, &found)| found)
    }

    /// The `index`th name of the declaration `decl` as seen from `place`.
    pub(in crate::sema) fn declared(
        &self,
        place: Place,
        decl: AstId,
        index: usize,
    ) -> Option<Declared> {
        let key = (decl, u32::try_from(index).ok()?);

        self.find(place, |frame| frame.declared.get(&key), |a, b| a.ty == b.ty)
            .map(|(_, &found)| found)
    }

    /// What `get` finds in the frame of `place`, and where. Syntax checked in another frame than
    /// the syntax around it is found in the unit's other frames and in the procedures written
    /// inside it, when they all agree (`same`).
    fn find<'a, T>(
        &'a self,
        place: Place,
        get: impl Fn(&'a Frame) -> Option<&'a T>,
        same: impl Fn(&T, &T) -> bool,
    ) -> Option<(Place, &'a T)> {
        let tree = self.trees.get(&place.unit)?;

        if let Some(found) = tree.frames.get(place.frame.0 as usize).and_then(&get) {
            return Some((place, found));
        }

        let mut units = vec![place.unit];
        let mut found: Option<(Place, &T)> = None;
        let mut next = 0;

        while let Some(&unit) = units.get(next) {
            next += 1;

            let Some(tree) = self.trees.get(&unit) else {
                continue;
            };

            for (at, frame) in tree.frames.iter().enumerate() {
                let Some(here) = get(frame) else {
                    continue;
                };

                match found {
                    Some((_, first)) if !same(first, here) => return None,
                    Some(_) => {}
                    None => {
                        let place = Place {
                            unit,
                            frame: FrameId(at as u32),
                        };

                        found = Some((place, here));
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
            || self.src.sources.may_export_bodies())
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

    /// The procedure checking made of the literal with the header `header`, written in the body
    /// `place` is part of. `None` when it made none, or one for each of several expansions.
    pub(in crate::sema) fn literal_proc(&self, place: Place, header: AstId) -> Option<ProcId> {
        let mut made = self
            .meta
            .typed
            .nested(place.unit)
            .iter()
            .copied()
            .filter(|&proc| {
                let info = self.proc(proc);

                info.generic.is_none() && info.lit.header.id == header
            });
        let first = made.next()?;

        made.next().is_none().then_some(first)
    }

    /// Records the variable the `index`th name of the declaration `decl` declares, if anything
    /// reads it.
    pub(in crate::sema) fn note_declared(
        &mut self,
        f: &FnCtx,
        scope: ScopeId,
        (decl, index): (AstId, usize),
        ty: TypeId,
        entity: Option<EntityId>,
    ) {
        if let Some(place) = self.typed_place(f, scope) {
            let declared = Declared {
                ty,
                entity,
            };

            self.meta
                .typed
                .record_declared(place, decl, index, declared);
        }
    }

    /// Records the entity each parameter and named return of `header` is in `scope`, if anything
    /// reads it: parameters by their position, then returns by theirs after the last parameter.
    pub(in crate::sema) fn note_parameters(
        &mut self,
        f: &FnCtx,
        scope: ScopeId,
        header: &crate::ast::ProcHeader,
    ) {
        if !self.typed_wanted(f.expression_code) {
            return;
        }

        let params = header.params.iter().map(|param| param.name);
        let returns = header.returns.iter().map(|result| result.name);

        for (index, name) in params.chain(returns).enumerate() {
            let Some(name) = name else {
                continue;
            };

            // A return named like a parameter makes no variable of its own.
            if index >= header.params.len()
                && header
                    .params
                    .iter()
                    .any(|param| param.name.is_some_and(|param| param.name == name.name))
            {
                continue;
            }

            let found = self
                .scope_names(scope, name.name)
                .and_then(|ids| ids.first().copied());

            if let Some(id) = found
                && let crate::sema::scope::EntityKind::Local {
                    ty, ..
                } = self.entity(id).kind
            {
                self.note_declared(f, scope, (header.id, index), ty, Some(id));
            }
        }
    }

    /// Records the type of a declaration of a file, a module or a struct (`index`th name of
    /// `decl`, declared in `scope`), if anything reads it.
    pub(in crate::sema) fn note_declaration_type(
        &mut self,
        scope: ScopeId,
        (decl, index): (AstId, usize),
        ty: TypeId,
    ) {
        if self.typed_wanted(None)
            && let Some(unit) = self.unit_of_scope(scope)
        {
            let declared = Declared {
                ty,
                entity: None,
            };

            self.meta
                .typed
                .record_declared(Place::root(unit), decl, index, declared);
        }
    }

    /// Records what the member access `node` of `base` refers to, if anything reads it.
    pub(in crate::sema) fn note_member(
        &mut self,
        f: &FnCtx,
        scope: ScopeId,
        node: AstId,
        base: &Operand,
        name: Sym,
    ) {
        if let Some(place) = self.typed_place(f, scope)
            && let Some(target) = self.member_target(base, name)
        {
            self.meta.typed.record_target(place, node, target);
        }
    }

    /// What the member `name` of `base` (a value, a type or a module) refers to.
    pub(in crate::sema) fn member_target(&mut self, base: &Operand, name: Sym) -> Option<Target> {
        let found = match base {
            Operand::Module(module) => {
                let scope = self.ns.modules[module.0 as usize].scope;

                self.lookup(scope, name).ok()?
            }
            Operand::Type(ty) => return self.type_member_target(*ty, name),
            other => return self.type_member_target(other.ty(), name),
        };

        found.first().copied().map(Target::Entity)
    }

    /// What the member `name` of a value or constant of `ty` (or of a pointer to one) refers to.
    pub(in crate::sema) fn type_member_target(&mut self, ty: TypeId, name: Sym) -> Option<Target> {
        let ty = self.ty.types.pointee(ty).unwrap_or(ty);

        if self
            .ty
            .types
            .as_struct(self.ty.types.repr_struct(ty))
            .is_some()
        {
            return match self.struct_constant(ty, name).ok()? {
                Some(ids) => ids.first().copied().map(Target::Entity),
                None => self.names_field(ty, name).ok()?.then_some(Target::Field {
                    owner: ty,
                    name,
                }),
            };
        }

        let TypeKind::Enum(id) = *self.ty.types.kind(ty) else {
            return None;
        };

        self.ty
            .enum_member_entities
            .get(&id)?
            .iter()
            .find(|(member, _)| *member == name)
            .map(|&(_, entity)| Target::Entity(entity))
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
