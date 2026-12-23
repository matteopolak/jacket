//! Scopes, entities and name lookup.
mod bindings;
mod builtins;
mod expand;
mod lookup;
mod model;
mod module_lookup;

pub(crate) use self::bindings::already_declared;
pub(crate) use self::expand::may_overload;
pub use self::model::{
    Builtin, BuiltinProc, Entity, EntityId, EntityKind, EntityState, Found, ImportEntry, Pending,
    PendingState, Resolved, Scope, ScopeId, ScopeKind, UseFlag, UsingEntry, UsingProvider,
};
pub use self::module_lookup::filter_hides;
