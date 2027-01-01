//! Structs, enums and polymorphic structs: declaration, layout, member
//! access, default initialization and aggregate literals.
mod access;
mod defaults;
mod fields;
mod layout;
mod literal_hints;
pub(in crate::sema) use literal_hints::LitMisfit;
mod literals;
mod macro_members;
pub(crate) use self::macro_members::ExpandedMembers;
mod members;
mod model;
mod poly;
pub(in crate::sema) use poly::DeferredModify;
mod using_members;

pub(crate) use self::literals::{write_agg, write_first_agg};
pub(crate) use self::model::{
    CollectedFields, MemberAlias, PathStep, PolyStruct, StructMembers, StructSource,
};
pub(super) use self::model::{FieldUsing, UsingFilters};
