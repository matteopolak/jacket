//! The typed tree: what checking decided about the syntax it checked, kept for whoever reads the
//! program afterwards (code export, for types, calls, names and local declarations).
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
//! they disagree, the one written node stands for several and has no single answer. A macro's
//! own body is never checked by itself: what is known of it is what its expansions agree on.
//!
//! **Lifetime.** Nothing is built unless compile-time code can ask for typed code
//! (`Compiler::typed_wanted`). A body's tree is dropped when the body fails and when it is
//! checked again, so a modified body replaces its tree.
use super::binary::operation::Operation;
use super::lower::{FnCtx, Operand};
use super::scope::{EntityId, ScopeId, ScopeKind};
use super::{Compiler, HashMap, ProcId, Sym, TypeId};
use crate::ast::AstId;
use crate::ide::Recorder;
use crate::source::Span;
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

/// What checking an expression left for its type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sema) enum Recorded {
    Type(TypeId),
    /// A name standing for one procedure. Its type is made when typed code reads it: making it
    /// while checking would lay out the types the signature names before the program is ready
    /// for them.
    Procedure(ProcId),
}

impl From<TypeId> for Recorded {
    fn from(ty: TypeId) -> Self {
        Self::Type(ty)
    }
}

/// The facts of one node as a unit's frames give them.
enum Found<'a, T> {
    Nothing,
    One(Place, &'a T),
    /// The written node stands for several that do not agree.
    Several,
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
    /// What each built-in binary operator does.
    operations: HashMap<AstId, Operation>,
    /// What names and member accesses refer to. A call's callee has none: it is described by
    /// its [`TypedCall`].
    names: HashMap<AstId, Target>,
    /// The type of each expression.
    types: HashMap<AstId, Recorded>,
    /// For each `return`, known by its first value: which value goes to each result in turn.
    returns: HashMap<AstId, Box<[u32]>>,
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
    /// Where each unit's tree is in `trees`.
    units: HashMap<Unit, usize>,
    trees: Vec<Tree>,
    /// The unit recorded into last: checking records many facts of one unit in a row.
    last: Option<(Unit, usize)>,
    /// The frames each macro's body was checked in, which is all that is known of the body as
    /// written in the macro.
    expansions: HashMap<ProcId, Vec<Place>>,
}

impl TypedTrees {
    /// A new frame of `unit`, for one expansion.
    pub(in crate::sema) fn new_frame(&mut self, unit: Unit) -> Place {
        let frames = &mut self.tree_mut(unit).frames;
        let frame = FrameId(u32::try_from(frames.len()).expect("fewer frames than ids"));

        frames.push(Frame::default());
        Place {
            unit,
            frame,
        }
    }

    /// [`Self::new_frame`] for an expansion of the macro `proc`.
    pub(in crate::sema) fn new_expansion(&mut self, unit: Unit, proc: ProcId) -> Place {
        let place = self.new_frame(unit);

        self.expansions.entry(proc).or_default().push(place);
        place
    }

    fn frame_mut(&mut self, place: Place) -> &mut Frame {
        &mut self.tree_mut(place.unit).frames[place.frame.0 as usize]
    }

    /// The tree of `unit`, made if it has none.
    fn tree_mut(&mut self, unit: Unit) -> &mut Tree {
        let at = match self.last {
            Some((last, at)) if last == unit => at,
            _ => {
                let at = *self.units.entry(unit).or_insert_with(|| {
                    self.trees.push(Tree::default());
                    self.trees.len() - 1
                });

                self.last = Some((unit, at));
                at
            }
        };

        &mut self.trees[at]
    }

    /// The tree of `unit`, if checking left one.
    fn tree(&self, unit: Unit) -> Option<&Tree> {
        self.units.get(&unit).map(|&at| &self.trees[at])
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

    pub(in crate::sema) fn record_operation(
        &mut self,
        place: Place,
        node: AstId,
        operation: Operation,
    ) {
        self.frame_mut(place).operations.insert(node, operation);
    }

    /// The operation just recorded for `node`.
    pub(in crate::sema) fn take_operation(&mut self, place: Place, node: AstId) -> Operation {
        self.frame_mut(place)
            .operations
            .remove(&node)
            .expect("checking recorded the operation")
    }

    /// What the `return` starting with the value `first` writes, in the order of the results.
    pub(in crate::sema) fn return_order(&self, place: Place, first: AstId) -> Option<&[u32]> {
        match self.find(place, |frame| frame.returns.get(&first), PartialEq::eq) {
            Found::One(_, order) => Some(order),
            _ => None,
        }
    }

    /// Records what the name `node` refers to.
    pub(in crate::sema) fn record_target(&mut self, place: Place, node: AstId, target: Target) {
        self.frame_mut(place).names.insert(node, target);
    }

    /// Records the type of the expression `node`, the last check of it winning.
    pub(in crate::sema) fn record_type(&mut self, place: Place, node: AstId, ty: Recorded) {
        self.frame_mut(place).types.insert(node, ty);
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
        self.tree_mut(unit).nested.push(proc);
    }

    /// The procedures written inside `unit`.
    pub(in crate::sema) fn nested(&self, unit: Unit) -> &[ProcId] {
        self.tree(unit).map_or(&[], |tree| &tree.nested)
    }

    /// The types recorded in `unit`.
    #[cfg(test)]
    pub(in crate::sema) fn types(&self, unit: Unit) -> impl Iterator<Item = Recorded> + '_ {
        self.tree(unit)
            .into_iter()
            .flat_map(|tree| &tree.frames)
            .flat_map(|frame| frame.types.values().copied())
    }

    /// Whether checking left a tree for `unit`.
    pub(in crate::sema) fn has(&self, unit: Unit) -> bool {
        self.units.contains_key(&unit)
    }

    /// Forgets `unit`'s tree.
    pub(in crate::sema) fn remove(&mut self, unit: Unit) {
        // The slot stays, empty; only a body checked again leaves one behind.
        if let Some(at) = self.units.remove(&unit) {
            self.trees[at] = Tree::default();
            self.last = None;
        }
    }

    /// The call `node` as seen from `place`, and the place it was recorded at.
    pub(in crate::sema) fn call(&self, place: Place, node: AstId) -> Option<(Place, &TypedCall)> {
        let found = self.find(
            place,
            |frame| frame.calls.get(&node),
            |a, b| a.callee == b.callee && a.args == b.args,
        );

        match found {
            Found::One(at, call) => Some((at, call)),
            _ => None,
        }
    }

    /// What the name or member access `node` refers to, as seen from `place`.
    pub(in crate::sema) fn target(&self, place: Place, node: AstId) -> Option<Target> {
        match self.find(place, |frame| frame.names.get(&node), PartialEq::eq) {
            Found::One(_, &target) => Some(target),
            _ => None,
        }
    }

    /// Whether `node` was checked in the frame of `place` itself.
    pub(in crate::sema) fn checked_here(&self, place: Place, node: AstId) -> bool {
        self.tree(place.unit)
            .and_then(|tree| tree.frames.get(place.frame.0 as usize))
            .is_some_and(|frame| frame.types.contains_key(&node))
    }

    /// The type of the expression `node` as seen from `place`; `Some(None)` when the written
    /// node was checked to several.
    pub(in crate::sema) fn ty(&self, place: Place, node: AstId) -> Option<Option<Recorded>> {
        match self.find(place, |frame| frame.types.get(&node), PartialEq::eq) {
            Found::One(_, &ty) => Some(Some(ty)),
            Found::Several => Some(None),
            Found::Nothing => None,
        }
    }

    /// The `index`th name of the declaration `decl` as seen from `place`.
    pub(in crate::sema) fn declared(
        &self,
        place: Place,
        decl: AstId,
        index: usize,
    ) -> Option<Declared> {
        let key = (decl, u32::try_from(index).ok()?);

        match self.find(place, |frame| frame.declared.get(&key), |a, b| a.ty == b.ty) {
            Found::One(_, &found) => Some(found),
            _ => None,
        }
    }

    /// What `get` finds in the frame of `place`, and where. Syntax checked in another frame than
    /// the syntax around it is found in the unit's other frames, in the procedures written
    /// inside it and, for a macro's own body, in its expansions, when they all agree (`same`).
    fn find<'a, T>(
        &'a self,
        place: Place,
        get: impl Fn(&'a Frame) -> Option<&'a T>,
        same: impl Fn(&T, &T) -> bool,
    ) -> Found<'a, T> {
        let frame = |place: Place| self.tree(place.unit)?.frames.get(place.frame.0 as usize);

        if let Some(found) = frame(place).and_then(&get) {
            return Found::One(place, found);
        }

        let expansions = match place.unit {
            Unit::Body(proc) => self.expansions.get(&proc).map_or(&[][..], Vec::as_slice),
            _ => &[],
        };
        let mut units = vec![place.unit];
        let mut next = 0;

        while let Some(&unit) = units.get(next) {
            next += 1;

            for &proc in self.nested(unit) {
                let nested = Unit::Body(proc);

                if !units.contains(&nested) {
                    units.push(nested);
                }
            }
        }

        let places = units.iter().flat_map(|&unit| {
            let frames = self.tree(unit).map_or(0, |tree| tree.frames.len());

            (0..frames).map(move |at| Place {
                unit,
                frame: FrameId(at as u32),
            })
        });
        let mut found: Found<'a, T> = Found::Nothing;

        for place in places.chain(expansions.iter().copied()) {
            let Some(here) = frame(place).and_then(&get) else {
                continue;
            };

            match found {
                Found::One(_, first) if !same(first, here) => return Found::Several,
                Found::One(..) => {}
                _ => found = Found::One(place, here),
            }
        }

        found
    }
}

impl Compiler {
    /// Records the order the values of a `return` are written to the results in: `slots[i]` is
    /// the value result `i` is given, if one is.
    pub(in crate::sema) fn note_return(
        &mut self,
        f: &FnCtx,
        scope: ScopeId,
        values: &[jaic_syntax::ast::Arg],
        slots: impl IntoIterator<Item = Option<usize>>,
    ) {
        let Some(first) = values.first() else {
            return;
        };
        let Some(place) = self.typed_place(f, scope) else {
            return;
        };
        let order = slots
            .into_iter()
            .flatten()
            .map(|at| u32::try_from(at).expect("fewer values than ids"))
            .collect();

        self.meta
            .typed
            .frame_mut(place)
            .returns
            .insert(first.value.id, order);
    }

    /// Records the type of the expression `node` that `f` checked, if anything reads it.
    pub(in crate::sema) fn note_type(&mut self, f: &FnCtx, node: AstId, ty: impl Into<Recorded>) {
        let ty = ty.into();

        if !self.types_wanted(f) || ty == Recorded::Type(TypeId::COMPILE_TIME) {
            return;
        }

        let place = f
            .typed
            .or_else(|| f.expression_code.map(|code| Place::root(Unit::Code(code))))
            .or_else(|| f.proc.map(|proc| Place::root(Unit::Body(proc))))
            .or_else(|| {
                let scope = f.expression_scope?;

                self.unit_of_scope(scope).map(Place::root)
            });

        if let Some(place) = place {
            self.meta.typed.record_type(place, node, ty);
        }
    }

    /// [`Self::note_type`] for an expression of a constant evaluated in `scope`, outside any
    /// body.
    pub(in crate::sema) fn note_constant_type(&mut self, scope: ScopeId, node: AstId, ty: TypeId) {
        if self.typed_wanted(None)
            && let Some(unit) = self.unit_of_scope(scope)
        {
            self.meta
                .typed
                .record_type(Place::root(unit), node, ty.into());
        }
    }

    /// Records the type name `node`, read as the type it names without checking an expression.
    pub(in crate::sema) fn note_type_name(&mut self, scope: ScopeId, node: AstId, name: Sym) {
        if !self.typed_wanted(None) {
            return;
        }

        self.note_constant_type(scope, node, TypeId::TYPE);

        if let Some(unit) = self.unit_of_scope(scope)
            && let Ok(found) = self.lookup(scope, name)
            && let Some(&entity) = found.first()
        {
            self.meta
                .typed
                .record_target(Place::root(unit), node, Target::Entity(entity));
        }
    }

    /// Whether the types of what `f` checks are read. A check that only asks for a type leaves
    /// none, unless it is of quoted code being exported.
    pub(in crate::sema) fn types_wanted(&self, f: &FnCtx) -> bool {
        (!f.type_only || f.expression_code.is_some()) && self.typed_wanted(f.expression_code)
    }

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

    /// Where the facts lowering reads go: kept whether or not anything else reads the tree.
    pub(in crate::sema) fn lowering_place(&self, f: &FnCtx, scope: ScopeId) -> Option<Place> {
        f.typed
            .or_else(|| f.expression_code.map(|code| Place::root(Unit::Code(code))))
            .or_else(|| f.proc.map(|proc| Place::root(Unit::Body(proc))))
            .or_else(|| self.unit_of_scope(scope).map(Place::root))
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

        if let Some(record) = self.ty.types.as_struct(self.ty.types.repr_struct(ty)) {
            let field = Target::Field {
                owner: ty,
                name,
            };
            // A field of the struct itself, which no constant may share its name with. Looking
            // for it first leaves the walk through `using` members to the other names.
            let fields = &self.ty.types.struct_info(record).fields;

            if fields.iter().any(|field| field.name == Some(name)) {
                return Some(field);
            }

            return match self.struct_constant(ty, name).ok()? {
                Some(ids) => ids.first().copied().map(Target::Entity),
                None => self.find_member(ty, name, Span::NONE).ok()?.map(|_| field),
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
