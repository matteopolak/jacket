//! Types and what sema keeps per type: struct declarations and layout inputs, `Type_Info`
//! globals, default values and initializers.

use std::sync::Arc;

use super::{EntityId, ScopeId, structs, value};
use crate::ast;
use crate::fxhash::{HashMap, HashSet};
use crate::intern::Sym;
use crate::ir;
use crate::types::{StructId, TypeId, Types};

/// Types and what the compile keeps per type.
pub struct TypeState {
    /// What the cache answered so far, to be checked again if the type table is read.
    pub(in crate::sema) taken: super::unit_cache::TakenList,
    /// The type table.
    pub types: Types,
    /// The second numbers of constants (`Origin::Unsigned`), each once.
    pub(in crate::sema) written: super::binary::high_bit::Numbers,
    /// Source and lexical context of nominal enums and distinct types.
    pub nominal_origins: HashMap<TypeId, (crate::source::Span, super::ScopeId)>,
    /// Polymorphic struct declarations, indexed by `PolyStructId`.
    pub poly_structs: Vec<structs::PolyStruct>,
    /// Struct declaration AST per struct (for layout).
    pub struct_asts: HashMap<StructId, structs::StructSource>,
    /// Field type queries do not require storage layout or declaration reordering.
    pub field_types: HashMap<ScopeId, HashMap<Sym, TypeId>>,
    pub(in crate::sema) field_declarations: HashMap<ScopeId, HashMap<Sym, Arc<ast::Decl>>>,
    pub(in crate::sema) field_type_pending: HashSet<(ScopeId, ast::AstId)>,
    pub(in crate::sema) field_filter_cache: HashMap<(ScopeId, ast::AstId), ast::UsingFilter>,
    pub(in crate::sema) field_filter_pending: HashSet<(ScopeId, ast::AstId)>,
    pub(in crate::sema) field_using_order: HashMap<ScopeId, Vec<structs::FieldUsing>>,
    /// Structs whose layout failed, with the epoch of the failure (`layout_failure_epoch`): asked
    /// again before anything changed, the layout fails the same way without evaluating its
    /// members (and everything their lookups lay out) once more.
    pub(in crate::sema) layout_failures:
        HashMap<crate::types::StructId, (u64, Box<crate::diagnostics::Diagnostic>)>,
    /// The `#Context` type, once it is known.
    pub context_type: Option<TypeId>,
    /// `#modify` blocks of polymorphic structs instantiated during the layout of `Context`: the
    /// instance exists with the arguments as written, and the block runs once `Context` is
    /// complete (`run_deferred_struct_modifies`).
    pub(in crate::sema) deferred_modifies: Vec<super::structs::DeferredModify>,
    /// `Type_Info` globals per type.
    pub infos: HashMap<TypeId, ir::GlobalId>,
    /// `Type_Info` globals whose descriptor could not be built yet (`type_info_global`).
    pub(in crate::sema) failed_infos: HashMap<TypeId, ir::GlobalId>,
    /// While `defer_infos` is set, a descriptor that cannot be built yet keeps its global and
    /// is queued in `deferred_infos`. `strict_sizes` makes a descriptor fail rather than
    /// record an unknown size.
    pub(in crate::sema) defer_infos: bool,
    pub(in crate::sema) strict_sizes: bool,
    pub(in crate::sema) deferred_infos: Vec<TypeId>,
    /// Where each field of the descriptor types is, and its type (`info_member`).
    pub(in crate::sema) info_members: HashMap<(TypeId, &'static str), (u64, TypeId)>,
    /// The types in `types: ..Type` of each instance of a polymorphic struct.
    pub(in crate::sema) variadic_cases: HashMap<TypeId, Vec<TypeId>>,
    pub(in crate::sema) cases_building: Vec<TypeId>,
    /// Descriptors being built right now: they are empty until the build ends.
    pub(in crate::sema) building_infos: Vec<(TypeId, ir::GlobalId)>,
    /// The struct whose descriptor is being built without its constants, so that code its
    /// constants run reads its fields (`type_info_global`).
    pub(in crate::sema) fields_only_info: Option<TypeId>,
    /// Descriptors only a compile-time `get_type_table()` made (kept out of the runtime table
    /// until real code asks for them), the table's state when it was last built, and the
    /// public type-table primitives once the program references them.
    pub(in crate::sema) snapshot_infos: HashSet<TypeId>,
    pub(in crate::sema) in_snapshot: bool,
    pub(in crate::sema) snapshot_key: (usize, usize, usize),
    /// How many entities there were when the last table resolved the declared types.
    pub(in crate::sema) snapshot_declared: usize,
    /// The plain structs and enums declared at file, module and root level, among the first
    /// `declared_types_seen` entities.
    pub(in crate::sema) declared_types: Vec<EntityId>,
    pub(in crate::sema) declared_types_seen: usize,
    /// The types the last table left out because the compiler was in the middle of them.
    pub(in crate::sema) snapshot_unfinished: Vec<TypeId>,
    /// The types a table has listed so far, in the order it lists them
    /// (`Compiler::types_for_table`).
    pub(in crate::sema) table_order: Vec<TypeId>,
    /// The place of each type in `table_order`, by its number; `u32::MAX` when it has none.
    pub(in crate::sema) table_ranks: Vec<u32>,
    pub(in crate::sema) table_funcs: HashSet<ir::FuncId>,
    /// `compiler_set_type_info_flags` bits per struct (`Type_Info_Flags`).
    pub info_flags: HashMap<TypeId, u32>,
    /// Types of anonymous declarations, by the declaration and the scope it is in.
    pub anonymous: HashMap<(ast::AstId, ScopeId), TypeId>,
    /// The shapes `#type (value: *$T)` aliases name: patterns that match types, not values.
    pub(in crate::sema) poly_aliases: HashSet<TypeId>,
    /// Set while matching an array or slice element pattern, where `$T/Struct` does not
    /// require the argument to derive from the struct.
    pub(in crate::sema) in_element_pattern: bool,
    pub(in crate::sema) enum_member_scopes: HashMap<TypeId, ScopeId>,
    /// Where an enum writes its backing type (`enum u8 { ... }`), for the fix that widens it.
    pub(in crate::sema) enum_base_spans: HashMap<TypeId, crate::source::Span>,
    /// Names an enum reaches through `using Other;` in its body, with their values. They are
    /// not members of the enum.
    pub(crate) enum_borrowed: HashMap<TypeId, Vec<(Sym, EntityId)>>,
    /// The entity of each declared member of an enum, in declaration order. A name another
    /// enum borrows with `using` refers to one of these.
    pub(crate) enum_member_entities: HashMap<crate::types::EnumId, Vec<(Sym, EntityId)>>,
    /// `using,only(...) field.path;` aliases declared in struct bodies.
    pub member_aliases: HashMap<StructId, Vec<structs::MemberAlias>>,
    /// `using,only(..)`/`using,except(..)` on struct members: field index and filter.
    pub(in crate::sema) using_filters: HashMap<StructId, structs::UsingFilters>,
    /// Each struct's members, collected once, before its storage is laid out.
    pub(in crate::sema) struct_members: HashMap<StructId, Arc<structs::StructMembers>>,
    /// Field items of structs whose members are collected but whose storage is not laid out.
    pub(in crate::sema) collected_fields: HashMap<StructId, structs::CollectedFields>,
    /// Structs whose members are being collected for a member query, outside a layout.
    pub(in crate::sema) members_collecting: HashSet<StructId>,
    /// Constant image of each type's default value; `None` means all zero.
    pub default_images: HashMap<TypeId, Option<Arc<value::Aggregate>>>,
    /// Globals that hold default images of types whose default is not all zero, by type.
    pub default_globals: HashMap<TypeId, ir::GlobalId>,
    /// The function that initializes a value of each type, by type.
    pub initializers: HashMap<TypeId, ir::FuncId>,
    /// Initializers whose body could not be built (`forget_initializer`).
    pub failed_initializers: HashMap<TypeId, ir::FuncId>,
    /// The stand-in `Type_Info_Struct` of each polymorphic struct, by its literal.
    pub generic_struct_infos: HashMap<ast::AstId, ir::GlobalId>,
}

impl TypeState {
    /// Empty state for a program laid out for `layout`.
    pub fn new(layout: crate::layout::DataLayout) -> Self {
        Self {
            types: Types::new(layout),
            nominal_origins: HashMap::default(),
            written: super::binary::high_bit::Numbers::default(),
            poly_structs: Vec::default(),
            struct_asts: HashMap::default(),
            field_types: HashMap::default(),
            field_declarations: HashMap::default(),
            field_type_pending: HashSet::default(),
            field_filter_cache: HashMap::default(),
            field_filter_pending: HashSet::default(),
            field_using_order: HashMap::default(),
            layout_failures: HashMap::default(),
            context_type: None,
            deferred_modifies: Vec::new(),
            infos: HashMap::default(),
            failed_infos: HashMap::default(),
            defer_infos: false,
            strict_sizes: false,
            deferred_infos: Vec::default(),
            info_members: HashMap::default(),
            variadic_cases: HashMap::default(),
            cases_building: Vec::default(),
            building_infos: Vec::default(),
            fields_only_info: None,
            snapshot_infos: HashSet::default(),
            in_snapshot: false,
            taken: Vec::default(),
            snapshot_key: (usize::MAX, 0, 0),
            snapshot_declared: 0,
            declared_types: Vec::default(),
            declared_types_seen: 0,
            snapshot_unfinished: Vec::default(),
            table_order: Vec::default(),
            table_ranks: Vec::default(),
            table_funcs: HashSet::default(),
            info_flags: HashMap::default(),
            anonymous: HashMap::default(),
            poly_aliases: HashSet::default(),
            in_element_pattern: false,
            enum_member_scopes: HashMap::default(),
            enum_base_spans: HashMap::default(),
            enum_borrowed: HashMap::default(),
            enum_member_entities: HashMap::default(),
            member_aliases: HashMap::default(),
            using_filters: HashMap::default(),
            struct_members: HashMap::default(),
            collected_fields: HashMap::default(),
            members_collecting: HashSet::default(),
            default_images: HashMap::default(),
            default_globals: HashMap::default(),
            initializers: HashMap::default(),
            failed_initializers: HashMap::default(),
            generic_struct_infos: HashMap::default(),
        }
    }
}

impl TypeState {
    /// The spans and syntax of the file an editor rebases kept in the tables only sema reads
    /// (see `Compiler::ide_rebase_file`); `ours` says whether a span is of that file.
    pub(crate) fn rebase_private(
        &mut self,
        r: &mut crate::ast::relocate::Relocator,
        ours: &dyn Fn(crate::source::Span) -> bool,
    ) {
        for span in self.enum_base_spans.values_mut() {
            r.span(span);
        }

        for decl in self.field_declarations.values().flat_map(HashMap::values) {
            if ours(decl.span) {
                r.decl(decl);
            }
        }
    }
}
