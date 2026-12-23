//! What the compiler expects the standard library to define.
//!
//! The prelude and a few modules are written in Jai, but the compiler reaches into them by
//! name: the types it builds descriptors from, the modules it loads itself, and the record
//! fields a metaprogram reads. Every such name is written here once, so the contract has one
//! place to read and to check. `crates/jaic/tests/lang_items.rs` resolves each [`PreludeType`] against the
//! real prelude and checks the sizes `crate::layout` assumes; the unit test below checks that
//! the prelude's sources declare every name.
//!
//! The compiler reaches into the Jai prelude and a few modules by name and by byte layout. `crates/jaic/src/lang_items.rs` lists every name; `crates/jaic/src/layout.rs` computes every size and offset of the built-in aggregates (`string`, array views, resizable arrays, `Any`, `Allocator`) from the target's `DataLayout`. Nothing else writes these down.
//!
//! ## Language items
//!
//! - `lang_items::modules` names the modules the compiler loads itself (`prelude`, `Preload`, `Runtime_Support`) and which are never offered as imports.
//! - `lang_items::record_fields` names the fields (`__address`, `__builtin`) of the records a metaprogram receives.
//! - `lang_items::PreludeType` is the closed set of prelude types the compiler builds values of (`Allocator`, `Type_Info` variants, `Source_Code_Location`, ...), looked up with `Compiler::preload_type`.
//! - `DataLayout::builtins()` gives the tables: a view is an `s64` count then the data pointer, a resizable array adds the `s64` capacity and an `Allocator` (two pointers), `Any` is a `*Type_Info` then a `*void`. Offsets follow the target's pointer size and `s64` alignment.
//!
//! ## Changing the contract
//!
//! - A new prelude type: add a `PreludeType` member. `crates/jaic/tests/lang_items.rs` resolves every member against the real prelude.
//! - A changed prelude struct that a table mirrors fails `the_builtin_layouts_match_the_prelude` until the table is updated.
//! - Read the pointer size from `DataLayout`, never a constant. Read and write program bytes through `DataLayout::read_uint`/`write_uint` and friends; clippy bans `from_/to_{le,ne}_bytes` outside host-only code, which carries an `#[allow]` with a reason.
//!
//! ## `#compiler` builtins
//!
//! Public `#compiler` operations bind directly to Rust handlers. Three private syntax queries remain for `Program_Print`; there are no Jai-facing workspace or record-builder transports.
//!
//! - `build/public_api/mod.rs` lists the public operation names. An explicit `#compiler "name"` selector beats the procedure name.
//! - Binding checks the parameter and result shapes and captures the declaration's real aggregate layouts and defaults. Compile-time calls enter Rust; runtime calls run the Jai body, or fail as compile-time only when there is none.
//! - Workspace options are decoded from public named fields into typed Rust settings (`builtin_keys.rs`). Target enums are translated by member name, so unsupported targets give option diagnostics.
//! - `__jaic_syntax_int`, `__jaic_syntax_string` and `__jaic_syntax_child` expose compiler-owned attributes missing from public code records. `Syntax_Key` in `stdlib/Program_Print/attributes.jai` must match Rust `SyntaxKey`.
//! - Query strings, views and message records belong to the compiler. Copy them before owning or freeing; `Default_Metaprogram` borrows `get_toplevel_command_line` rather than freeing it.
//!
//! To change them:
//!
//! - Public operation: update the registry, binding validation and handler under `build/public_api`, plus the Jai declaration.
//! - New syntax form for `compiler_get_code` / `compiler_modify_procedure`: add a mapping in `public_api/convert`, reading values only through the `Convert` readers so replay fingerprints stay complete. `code_roundtrips.rs` covers it.
//! - Syntax attribute: add the same key in Jai and Rust, and update the exporter and printers. `typed_builtin_keys.rs` and `meta_op_names.rs` guard both.

/// Modules the compiler loads or consults by name.
pub mod modules {
    /// The folder that holds the prelude's `module.jai`.
    pub const PRELUDE: &str = "prelude";

    /// What `#import "Preload"` and the prelude's own scope are called.
    pub const PRELOAD: &str = "Preload";

    /// The module that defines program entry, assertions and crash handling.
    pub const RUNTIME_SUPPORT: &str = "Runtime_Support";

    /// The allocator a context starts with.
    pub const DEFAULT_ALLOCATOR: &str = "Default_Allocator";

    /// The `Runtime_Support` type compile-time code keeps its temporary storage in.
    pub const TEMPORARY_STORAGE: &str = "Temporary_Storage";

    /// Modules the compiler loads itself; they are never offered as imports.
    pub const INTERNAL: &[&str] = &[PRELUDE, PRELOAD, RUNTIME_SUPPORT];
}

/// Fields of the records a metaprogram reads from the `Compiler` module.
pub mod record_fields {
    /// The address of this compiler's own descriptor for a type.
    pub const ADDRESS: &str = "__address";

    /// The name of a primitive type whose descriptor the metaprogram supplies.
    pub const BUILTIN: &str = "__builtin";
}

/// The types of the bootstrap prelude that the compiler builds values of or checks against,
/// named by the prelude's own spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreludeType {
    Allocator,
    ForFlags,
    Reg,
    SourceCodeLocation,
    StackTraceNode,
    StackTraceProcedureInfo,
    TypeInfo,
    TypeInfoArray,
    TypeInfoEnum,
    TypeInfoFloat,
    TypeInfoInteger,
    TypeInfoPointer,
    TypeInfoProcedure,
    TypeInfoString,
    TypeInfoStruct,
    TypeInfoStructMember,
    TypeInfoTaggedUnionBinding,
    TypeInfoVariant,
}

impl PreludeType {
    /// Every prelude type.
    pub const ALL: &'static [PreludeType] = &[
        PreludeType::Allocator,
        PreludeType::ForFlags,
        PreludeType::Reg,
        PreludeType::SourceCodeLocation,
        PreludeType::StackTraceNode,
        PreludeType::StackTraceProcedureInfo,
        PreludeType::TypeInfo,
        PreludeType::TypeInfoArray,
        PreludeType::TypeInfoEnum,
        PreludeType::TypeInfoFloat,
        PreludeType::TypeInfoInteger,
        PreludeType::TypeInfoPointer,
        PreludeType::TypeInfoProcedure,
        PreludeType::TypeInfoString,
        PreludeType::TypeInfoStruct,
        PreludeType::TypeInfoStructMember,
        PreludeType::TypeInfoTaggedUnionBinding,
        PreludeType::TypeInfoVariant,
    ];

    /// The name the prelude declares the type under.
    pub const fn name(self) -> &'static str {
        match self {
            PreludeType::Allocator => "Allocator",
            PreludeType::ForFlags => "For_Flags",
            PreludeType::Reg => "__reg",
            PreludeType::SourceCodeLocation => "Source_Code_Location",
            PreludeType::StackTraceNode => "Stack_Trace_Node",
            PreludeType::StackTraceProcedureInfo => "Stack_Trace_Procedure_Info",
            PreludeType::TypeInfo => "Type_Info",
            PreludeType::TypeInfoArray => "Type_Info_Array",
            PreludeType::TypeInfoEnum => "Type_Info_Enum",
            PreludeType::TypeInfoFloat => "Type_Info_Float",
            PreludeType::TypeInfoInteger => "Type_Info_Integer",
            PreludeType::TypeInfoPointer => "Type_Info_Pointer",
            PreludeType::TypeInfoProcedure => "Type_Info_Procedure",
            PreludeType::TypeInfoString => "Type_Info_String",
            PreludeType::TypeInfoStruct => "Type_Info_Struct",
            PreludeType::TypeInfoStructMember => "Type_Info_Struct_Member",
            PreludeType::TypeInfoTaggedUnionBinding => "Type_Info_Tagged_Union_Binding",
            PreludeType::TypeInfoVariant => "Type_Info_Variant",
        }
    }
}

#[cfg(test)]
mod prelude_type_tests {
    use super::PreludeType;

    #[test]
    fn every_prelude_type_is_declared_in_the_prelude() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib/prelude");
        let mut text = String::new();

        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();

            if path.extension().is_some_and(|e| e == "jai") {
                text.push_str(&std::fs::read_to_string(path).unwrap());
                text.push('\n');
            }
        }

        for ty in PreludeType::ALL {
            let declared = text.lines().any(|line| {
                line.trim_start()
                    .strip_prefix(ty.name())
                    .is_some_and(|rest| rest.trim_start().starts_with("::"))
            });

            assert!(declared, "{} is not declared in stdlib/prelude", ty.name());
        }
    }
}
