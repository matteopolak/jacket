//! The keys of a recipe file (docs/tools/recipes.md). `[bindings]` is the generator's `Module`
//! (tools/bindings/generator/engine.jai) under kebab-case names, and is written back to it under
//! the generator's own.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Where the headers and sources of a library come from.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
    /// An archive the upstream project publishes.
    #[default]
    Archive,
    /// An SDK installed on this machine; its version is the SDK's.
    Sdk,
}

/// `[source]`.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Source {
    pub kind: SourceKind,
    /// How the version strings order, as `jacket dep` reads tags; `semver` when absent.
    pub scheme: String,
    /// The upstream tag, with `{version}`.
    pub tag: String,
    /// What the tag writes between the version's numbers, when it is not `.`.
    pub separator: String,
    /// The archive, with `{tag}`, `{version}` and `{numbers}` (the version as the tag writes it).
    pub url: String,
    /// The folder of the archive that holds the source, with the same placeholders as `url`.
    pub root: String,
    /// The git repository whose tags are the releases.
    pub repository: String,
    /// Files of the source copied beside what is built.
    pub license: Vec<String>,
    /// Files of the source whose licence comments (an XML file's `<copyright>`) are gathered into
    /// `THIRD-PARTY-NOTICES.txt` beside what is built. `folder/*.ext` names a folder's files.
    pub notices: Vec<String>,
    /// Patches beside the recipe, applied in order to a copy of the source.
    pub patches: Vec<String>,
    /// Headers of the source that its configure step writes from `<name>.in`: jacket writes each in the copy,
    /// with nothing configured.
    pub configured: Vec<String>,
}

/// A version of `[versions]`: a hash, or a table for a release whose archive `[source]` cannot
/// name.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Pin {
    pub sha256: String,
    /// Replaces `source.url`.
    pub url: String,
    /// Replaces `source.root`.
    pub root: String,
    /// The commit of a version that no tag names; its version ends in `-` and the commit's start.
    pub commit: String,
    /// Instead of an archive, single files: each path with its sha256. The URL has `{file}` for the path.
    pub files: BTreeMap<String, String>,
    /// The hash of the archive of `[build.prebuilt]` for each target.
    pub prebuilt: BTreeMap<String, String>,
}

/// `[sources.<name>]`: another pinned archive, a header dependency or more to build. The recipe's
/// paths reach into it as `@<name>/...`.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Extra {
    /// Set by jacket from the table's name.
    #[serde(skip_deserializing)]
    pub name: String,
    /// Its own release, which `url` and `root` write as `{version}`.
    pub version: String,
    pub url: String,
    /// The folder of the archive that holds the source.
    pub root: String,
    /// Of the archive; of the list of `files` when it has those.
    pub sha256: String,
    /// As a version's `files`.
    pub files: BTreeMap<String, String>,
    /// Files copied beside what is built, as `<name>-<file>`.
    pub license: Vec<String>,
    /// As `source.notices`.
    pub notices: Vec<String>,
    /// As `source.patches`, for this source.
    pub patches: Vec<String>,
    /// The files `patches` names, as (name, text). Set by jacket.
    #[serde(skip_deserializing)]
    pub patch_texts: Vec<(String, String)>,
}

/// `[build]`: how the C and C++ sources become a library.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Build {
    /// The files to compile, relative to the source; `@recipe/<file>` is one beside the recipe.
    pub units: Vec<String>,
    /// Include folders, relative to the source.
    pub include: Vec<String>,
    pub defines: Vec<String>,
    pub cflags: Vec<String>,
    pub cxxflags: Vec<String>,
    /// Name prefixes of the symbols the shared library exports, for a library whose headers mark
    /// none. In C++ a prefix is of the class, the namespace or the free function. Every system then
    /// exports these, what the recipe's own C files define, and no more.
    pub exports: Vec<String>,
    /// System libraries the library needs, at its own link and at the program's.
    pub libraries: Vec<String>,
    /// The same for Apple frameworks.
    pub frameworks: Vec<String>,
    /// The oldest macOS the library runs on, when that is newer than the one it would be built for.
    pub minimum_macos: Option<String>,
    /// Arguments for one unit, before it.
    pub unit_flags: BTreeMap<String, Vec<String>>,
    /// C files beside the recipe, built into the library and read for their declarations.
    pub sources: Vec<String>,
    /// Headers beside the recipe, in the first include folder of the build and of the generator.
    pub headers: Vec<String>,
    /// Headers that every unit, and the generator, includes before anything else.
    pub forced_includes: Vec<String>,
    /// Builds the library with `CMake` instead of compiling `units`.
    pub cmake: Option<CMake>,
    /// Takes the library its project publishes instead of compiling one.
    pub prebuilt: Option<Prebuilt>,
}

impl Build {
    /// The files beside the recipe that the build reads, by name.
    pub(super) fn beside(&self) -> impl Iterator<Item = &str> {
        let own = self.sources.iter().chain(&self.headers);

        own.map(String::as_str).chain(
            self.units
                .iter()
                .filter_map(|unit| unit.strip_prefix("@recipe/")),
        )
    }
}

/// `[build.prebuilt]`: the archives a project publishes its library in, one for each target. Paths
/// are the archive's.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct Prebuilt {
    /// An archive, with `{tag}`, `{version}` and `{target}`.
    pub url: String,
    /// What `{target}` is for each of jacket's targets the project publishes.
    pub targets: BTreeMap<String, String>,
    #[serde(rename = "static")]
    pub static_library: String,
    #[serde(rename = "shared")]
    pub shared_library: String,
    /// What links a library to the DLL, on Windows.
    pub import_library: Option<String>,
    /// The source's `Cargo.lock`, for a library written in Rust: the licences of its crates are
    /// written beside it.
    pub cargo_lock: Option<String>,
}

/// `[build.cmake]`.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct CMake {
    /// The `CMake` target of the static library.
    #[serde(rename = "static")]
    pub static_target: String,
    /// The `CMake` target of the shared library.
    #[serde(rename = "shared")]
    pub shared_target: String,
    /// Arguments of the configure step.
    pub options: Vec<String>,
    /// The folder of the source with the project's `CMakeLists.txt`, when that is not the source's own.
    pub folder: Option<String>,
    /// A `CMake` file beside the recipe, included before the source's own, for what its configure step looks for.
    pub prelude: Option<String>,
    /// A `CMake` file beside the recipe, included after the source's targets.
    pub script: Option<String>,
}

impl CMake {
    /// The files beside the recipe that the build includes.
    pub fn beside(&self) -> impl Iterator<Item = &str> {
        self.prelude.iter().chain(&self.script).map(String::as_str)
    }
}

/// `bindings.system-headers`: what the library's headers include of the target's system, written
/// beside the recipe, so that they are read on a machine without that system's headers.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct SystemHeaders {
    /// The header beside the recipe that declares what the library takes from them.
    pub file: String,
    /// The includes it stands for, as `dispatch/dispatch.h`.
    pub names: Vec<String>,
}

/// One `[[bindings.objc-methods]]`.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct ObjcMethods {
    pub class: String,
    pub selectors: Vec<String>,
}

/// One `[[bindings.function-macro-types]]`.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct MacroTypes {
    pub name: String,
    pub parameters: Vec<String>,
    pub result: String,
}

/// One `[[bindings.typedef-from]]`.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct TypedefFrom {
    pub name: String,
    pub from: Vec<String>,
}

/// One `[[bindings.procedure-tables]]`: a struct with the functions that a program looks up while it runs.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProcedureTable {
    pub name: String,
    /// The sections of the headers it takes, in which a `*` stands for any text and `!` leaves one out.
    pub sections: Vec<String>,
    /// The module in the library's folder that leaves the struct out. With it, the struct is in the
    /// file `<name in lowercase>.jai`.
    #[serde(skip_serializing)]
    pub without: String,
}

impl Bindings {
    /// The files that a module of the library's folder leaves out, each with that module's name.
    pub fn optional_files(&self) -> impl Iterator<Item = (String, &str)> {
        let groups = self
            .groups
            .iter()
            .map(|group| (group.name.clone(), group.without.as_str()));
        let tables = self
            .procedure_tables
            .iter()
            .filter(|table| !table.without.is_empty())
            .map(|table| (table.name.to_lowercase(), table.without.as_str()));

        groups.chain(tables)
    }
}

/// One `[[bindings.groups]]`: declarations that a program can leave out.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(
    default,
    deny_unknown_fields,
    rename_all(deserialize = "kebab-case", serialize = "snake_case")
)]
pub struct Group {
    /// The declarations are in the file `<name>.jai`.
    pub name: String,
    /// The module in the library's folder that has every declaration but these.
    #[serde(skip_serializing)]
    pub without: String,
    /// The recipes of `[dependencies]` that only these declarations use: the other files do not import
    /// them, and the module without the group does not link them.
    #[serde(skip_serializing)]
    pub dependencies: Vec<String>,
    pub functions: bool,
    pub unlocated_functions: bool,
    pub names: Vec<String>,
    pub paths: Vec<String>,
    pub except_paths: Vec<String>,
}

/// `[bindings]`. What each option does is written beside the field of the same name in
/// tools/bindings/generator/engine.jai.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(
    default,
    deny_unknown_fields,
    rename_all(deserialize = "kebab-case", serialize = "snake_case")
)]
pub struct Bindings {
    /// Modules the declarations import.
    #[serde(skip_serializing)]
    pub imports: Vec<String>,
    /// Hand-written Jai files beside the recipe, loaded by the module.
    #[serde(skip_serializing)]
    pub helpers: Vec<String>,
    /// The library or framework of the target's system that the declarations bind, for a recipe
    /// that builds none.
    #[serde(skip_serializing)]
    pub system_library: String,
    #[serde(skip_serializing)]
    pub system_headers: Option<SystemHeaders>,
    /// Set by jacket from the recipe's name.
    #[serde(skip_deserializing)]
    pub name: String,
    /// The folder of the source that `headers` are relative to.
    pub folder: String,
    pub headers: Vec<String>,
    pub includes: Vec<String>,
    pub system_includes: Vec<String>,
    pub forced_includes: Vec<String>,
    pub system_types: Vec<String>,
    pub defines: Vec<String>,
    pub windows_defines: Vec<String>,
    pub library: String,
    pub prefix_libraries: Vec<[String; 2]>,
    pub preamble: String,
    pub pointer_difference: bool,
    pub exported: String,
    pub omit: Vec<String>,
    pub omit_prefixes: Vec<String>,
    pub omit_functions: Vec<String>,
    pub only: Vec<String>,
    pub shared_headers: Vec<String>,
    pub infer_macro_enums: Vec<String>,
    pub typedef_enums_from_macros: Vec<[String; 3]>,
    pub typedef_enums_from_constants: bool,
    pub bit_enums_are_flags: bool,
    pub c_enums: bool,
    pub typed_enums: bool,
    pub enum_constants: bool,
    pub enum_prefixes: Vec<[String; 2]>,
    pub typed_enum_constants: Vec<String>,
    pub paired_enums: bool,
    pub strip_enum_values_with_suffix: String,
    pub string_pair_overloads: bool,
    pub parameter_types: Vec<[String; 3]>,
    pub result_types: Vec<[String; 2]>,
    pub pointer_parameter_types: Vec<[String; 3]>,
    pub member_types: Vec<[String; 3]>,
    pub typedef_types: Vec<[String; 2]>,
    pub typedef_overrides: Vec<[String; 2]>,
    pub typedef_from: Vec<TypedefFrom>,
    pub unwrap: Vec<String>,
    pub bound_paths: Vec<String>,
    pub bind_referenced_types: bool,
    pub cplusplus: bool,
    pub microsoft_extensions: bool,
    pub com_interfaces: bool,
    pub objective_c: bool,
    pub objc_methods_only: bool,
    pub objc_methods: Vec<ObjcMethods>,
    pub flatten: Vec<String>,
    pub namespace_prefixes: Vec<[String; 2]>,
    pub objc_message_wrappers: bool,
    pub objc_superclasses: Vec<[String; 2]>,
    pub align_packed_records: bool,
    pub strip_prefix: Vec<String>,
    pub omit_bitfield_helpers: bool,
    pub renames: Vec<[String; 2]>,
    pub rename_functions: Vec<[String; 2]>,
    pub record_aliases: Vec<[String; 2]>,
    pub record_constants: Vec<String>,
    pub printf_wrappers: bool,
    pub function_macros: bool,
    pub function_macro_types: Vec<MacroTypes>,
    pub function_macro_parameter_types: Vec<[String; 2]>,
    pub member_defaults: bool,
    pub wrapper_prefix: String,
    pub wrapper_specifiers: String,
    pub wrapper_convention: String,
    pub groups: Vec<Group>,
    pub procedure_tables: Vec<ProcedureTable>,
    pub no_layout_checks: bool,
}
