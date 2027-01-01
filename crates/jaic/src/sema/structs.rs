//! Structs, enums and polymorphic structs: declaration, layout, member
//! access, default initialization and aggregate literals.
mod access;
mod defaults;
mod fields;
mod layout;
mod literal_hints;
pub(in crate::sema) use literal_hints::LitMisfit;
mod literals;
mod members;
mod model;
mod poly;
pub(in crate::sema) use poly::DeferredModify;
mod using_members;

/// What the expansion of a macro used in a struct body declares.
#[derive(Default)]
pub(crate) struct ExpandedMembers {
    /// Set once the statement turned out to expand a macro.
    pub expanded: bool,
    /// The backticked variables, each with the scope its type and value are read in.
    pub fields: Vec<(crate::sema::ScopeId, std::sync::Arc<crate::ast::Decl>)>,
}

pub(crate) use self::literals::{write_agg, write_first_agg};
pub(crate) use self::model::{
    CollectedFields, MemberAlias, PathStep, PolyStruct, StructMembers, StructSource,
};
pub(super) use self::model::{FieldUsing, UsingFilters};
