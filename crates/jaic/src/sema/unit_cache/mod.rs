//! The module cache: what a compile keeps of the standard library for the compiles that follow, and what it loads instead of parsing, declaring, lowering and compiling it again.
//!
//! Four kinds of thing are kept:
//!
//! - **Units:** the records of a standard library module (`records.rs`), so declaring it does not parse it.
//! - **Bodies:** a lowered library procedure, with the effects its lowering had (`bodies.rs`), and the same for the procedures of the program's own files (`program_files.rs`).
//! - **Compile-time answers:** the value a `#run` gave and what a `#modify` block did (`runs.rs`).
//! - **Compiled functions:** the machine code of one function (`jaic-cranelift/src/record.rs`, `jaic-direct/src/cache.rs`).
//!
//! The objects of a `-module_units` build are kept below the same folder, in `objects`, by the LLVM backend itself (`jaic-llvm/src/object_cache.rs`): their key says all they were made from, so they belong to no state of the library.
//!
//! They are held in memory by a [`UnitCache`], which every compile given the same cache shares, as `jailsp`'s workers do (bounded in bytes, 64 MiB by default, least recently used first), and, when a disk store is attached, in files that outlive the process. `jaic -cache DIR` attaches the store `DIR`; `jacket build`, `run` and `test` pass `<output folder>/cache/units`.
//!
//! The rule that shapes everything: a hit must give exactly what a compile without the cache gives, so any doubt is a miss. What cannot be replayed is declared from source every time.
//!
//! ## Units
//!
//! Only units of the standard library, and of the libraries jacket builds, are kept (`library_platform`), and only while the file system names one state of it (`FileSystem::stdlib_epoch`): an entry made in one state is never served in another. A unit is a module instance: its entry file and everything `#load`ed into it, with its `#module_parameters` as written. Only parameter values that read back as the same value and type can name a unit (`params.rs`): a bool, a string, an integer or enum member of a named type, a type.
//!
//! **Key** (`unit_cache_key`): the unit's path (below the standard library root) and its parameters, the target (`os`, `cpu`, `abi`, host, layout, long double, `msvc`), the folders `#import` searches and the preload, the modules of the library those folders replace, the project's bindings, the libraries jacket built that it finds and the `remap_import` and `provide_import` rules, the runtime-support settings, `backtrace_on_crash`, `debug_info` and `keep_expression_types`, and a hash of what the compile can change between calls (the program's own `#run`s).
//!
//! **Making the records.** After a compile, `fill_units` calls `export_unit` for each library unit the compile loaded and the cache does not know. The export compile loads only that unit, with the target and options of the compile that asked, resolves every declaration of its module and file scopes and checks no procedure bodies, so the records depend on the unit and those options alone. A build keeps only a share of the units it loaded (`CACHE_FILL_SHARE` in `jaic-cli`), so none is slowed by the rest; the units it leaves are kept by the next.
//!
//! **Records** hold only symbolic ids and plain data, never a dense id of the process that made them (`records_hold_no_dense_ids` reads `records.rs` and fails if one is named):
//!
//! - `UnitRef` (path and parameters as written), `EntityRef` (the chain of declared names, `Table.Entry`, and an `ordinal` among entities of one name in a scope, so each overload has an identity) and `TypeRef` (a structural type by shape, a nominal one by its declaring entity and, for an instance of a polymorphic struct, the arguments).
//! - One `EntityRecord` per declared name: its scope, position in declaration order (not `Entity::order`, which depends on what the process had declared), the statement's byte range, and how it resolved (`Outcome`): an answer (a constant as a `SymValue`, a procedure signature, a global, a declared type with its layout, a polymorphic template and where it is written), the diagnostic when resolving it failed, or nothing written for a module alias, a library or a foreign declaration, which resolve from syntax when asked.
//! - One `FileRecord` per source file, listing its top-level statements by the byte range to parse each again from.
//!   Most declarations also keep a **stub** (`parser/stub.rs`): what loading the file reads of the statement, so nothing is parsed until a name is looked up. A stub is a constant (name and where its value is), a `using` enum (the same, with each member's name and span, from which `declare.rs` declares the aliases) or a foreign variable (its type, a name behind any number of `*`, the library and the symbol). It is kept only when the statement made from it equals the parsed one (`same_shape`), member names included. A declaration with a note or a modifier has none.
//!
//! No unit, body or answer is kept of a module that imports one from outside the library, itself or through others (`beyond_library`): the library state does not name what that one holds.
//!
//! A unit whose export cannot be written is **refused**: its constants hold a `Code` or `Scope` value or a pointer into memory the unit does not own (`unserializable`), or the detector marked it for a reason below. The refusal is remembered, in memory and in the store, so the unit is declared from source without trying again. `codec.rs` is the byte form (little-endian, length-prefixed, a tag before each variant); `decode` rejects what it cannot read, so a damaged file is a miss.
//!
//! **Loading.** `import_unit` re-reads each statement from the byte ranges the records keep, into this compile's own files, and declares it with the code that declares it from source, so what declaring does besides making the entity is done as for an uncached unit. A plain integer, boolean or string constant starts resolved; every other entity resolves from its syntax when something asks. Loading makes the entity of every name the unit declares, used or not. `scope_names(scope, name)` finds the entities of one name; `scope_all_names(scope)` is for code that lists a scope (suggestions, completion, outline).
//!
//! ### Units that are always rerun
//!
//! While a program compiles, the places that see something a cached module could not replay mark the module with a `Reason` (`cache_report.rs`), and `-cache_stats` prints each imported module as `cached` or `rerun <reason>`. An export that finds a mark refuses the unit.
//!
//! | Reason | Trigger |
//! | --- | --- |
//! | `host-call` | compile-time code made a foreign call outside the pure allow-list |
//! | `compiler-api` | compile-time code called a `Compiler` operation that changes state or waits |
//! | `code-export` | a syntax tree or type was handed to compile-time code |
//! | `foreign-write` | the module writes names into another module (`#poke_name`) |
//! | `unserializable` | the module has a value that cannot be written to an artifact |
//! | `run-trap` | a `#run` in the module trapped, or the module failed to load |
//! | `cycle` | the module is part of an `#import` cycle |
//! | `host-twin` | in a cross build, a plain `#run` could not leave the target compiler for the host twin |
//!
//! ## Bodies
//!
//! A library body is stored with the effects its lowering had: the procedures it needed, in the order it asked for them, and the string literals it made. A compile that finds it asks for the same procedures, makes the same literals and takes the function with its numbers written again instead of checking the body. Storing fails closed: a body whose lowering did anything else (made a procedure or a type, reported something, ran compile-time code, added a global that is not a string) is checked every time. What the lint rules read of a body is kept with it (`marks.rs`) and made again when a compile takes it.
//!
//! The key (`body_key`) is the unit, file, name and ordinal of the procedure, a hash of the arguments of an instance, and, for a procedure of the program's own files, the text of its file. A file of the program has two keys (`program_files.rs`): its text, and its interface (its tokens with every procedure body left out), so an edit to one body leaves the stored bodies of other files valid. A file whose bodies could reach into others (a macro, a polymorphic procedure or struct, `#modify`, `#insert`, `#add_context`, `#code`, `#run`, `#assert` and a few more) counts its whole token list as interface, and a program that runs its own code while it compiles takes every file's text as its interface. In a file with `#location` or a macro the interface has the line and column of each token too. The options are in the key as well.
//!
//! What a run gives can come from outside every text: a file it read, the clock, the environment. Such values are hashed into the key of each body looked for from then on (`Outside`), as they reach a body through a constant, a type or a `#if`. One that cannot be hashed (a pointer into memory of the run) ends the use of bodies in that compile.
//!
//! ## Compiles that take nothing
//!
//! What a hit spares the compiler is also missing from what the compiler can report: which library declarations were resolved, which types exist, which `#run`s ran. So a compile that code can ask for these takes nothing from the cache (`library_epoch`): a workspace whose metaprogram names `Message_Typechecked` or asks for a performance report, and every workspace of a build in which a source names the type table (`SourceMap::may_list_types`).
//!
//! A source that names the table can arrive after things were taken: a `#run` prints and then a `#load` it decides brings the file. From then on nothing is taken, and before the table is read, what was taken is checked and run as without a cache, for the types that makes (`recheck.rs`). The types are in the order of their declarations, so when they were made does not show.
//!
//! ## Compile-time answers
//!
//! A `#run` is answered from the cache only when everything it could depend on is in its key (the code of the thunk, the options, the library state) and everything it did was a computation: no output, no clock, no foreign procedure outside the pure list, no compiler operation, no global left changed, and no code of the program being compiled. It is used only while no global has changed, as the run could read one. Temporary storage is not part of that: each run has its own (`sema/temporary.rs`). A constant made by a run is left out of its unit and made again, its run answered from the cache where that holds. Any doubt is a refusal, and a refusal is remembered.
//!
//! ## Disk store
//!
//! `disk.rs` documents the files. They live in `<root>/<build>-<target>/<library state>/seg-*.jcs`, where `<build>` names the compiler by what is in its executable (so a rebuilt compiler never reads what another build kept), `<target>` is the OS and CPU, and `<library state>` names the library path. A segment starts with the library files it was made from (those that any compile sharing the cache read, the workspaces of a build program included) and the size and modification time each had just before it was read; a reader that finds one changed discards and removes the segment. Segments are written to a temporary name and renamed, so a reader never sees half a file and concurrent compiles only add files. Small segments are merged when there are many, the oldest are removed when the folder passes its bound (512 MiB), and the folders of other states and of older builds are removed when the store opens. `jacket` keeps the store in the `cache` folder of the output folder.
//!
//! `-timings_raw` prints `unit cache: <hit> hit, <built> built, <refused> rerun`.
//!
//! ## Declaration-level edits
//!
//! A declaration enters a scope through one function that takes the statement and its place, whether it comes from loading a file, replaying a record, expanding an `#if` or an editor edit. `Compiler::ide_edit_declarations` (`ide/declarations.rs`) takes the changed declarations and re-checks only the bodies that looked up an affected name; while a body is checked each lookup is recorded as `(scope, name, outcome)`. The language server uses it to replace one top-level declaration in the kept compile (`replace_declaration` in `jai-language-server`).
//!
//! ## Compiled functions
//!
//! `CodeCache::key` hashes a function's IR with the numbers of functions, globals, foreign symbols and files replaced by what they stand for, so two compiles that numbered the program differently make the same key, together with a session key: the code generator's version, the target, `debug_info`, function sections, frame pointers, the macOS version and the ISA flags. What a hit gives is a `Stored` record: the code bytes, the relocations with each target named by what it is, the source positions with files as paths, and the unwind information. It is put into the object as a function that was just compiled, with the targets resolved to this compile's ids. Records are entries of kind `Code` in the same segment files. A function a backend cannot key is compiled each time.
//!
//! The above is Cranelift's. `-backend direct` keys the same way for x86-64 and arm64 (not wasm), with its own session key and record (`jaic-direct/src/cache.rs`).
mod bodies;
pub mod codec;
mod debug;
pub mod disk;
mod export;
mod import;
mod marks;
mod memory;
mod names;
mod params;
mod program_files;
mod recheck;
mod runs;
mod slots;
pub(in crate::sema) use export::relative_to;
pub(in crate::sema) use import::Replay;
pub mod records;

pub(in crate::sema) use bodies::EffectLog;
pub use bodies::{FileRef, GlobalRef, InstArg, NameRef, ProcRef, StoredBody, SymArg, SymType};
pub use debug::{StoredDebug, StoredVar};
pub use export::{
    ExportError, LoadedUnit, export_unit, export_unit_with, loaded_units, reexport_unit,
};
pub(in crate::sema) use marks::MarkIndex;
pub use marks::{MarkEntity, MarkImport, MarkLocal, MarkSpan, StoredMarks};
pub use memory::{CacheStats, Lookup, UnitCache, UnitKey, UnitUses};
pub(in crate::sema) use program_files::FileKeys as ProgramFileKeys;
pub(in crate::sema) use recheck::{Taken, TakenList, TakenRun};
pub(in crate::sema) use runs::{Cleared, ModifySlot, Outside, RunSlot};
pub use runs::{RunSnapshot, StoredModify, StoredValue};
pub(in crate::sema) use slots::BodySlot;

/// The file of the unit whose path (as `UnitRef::path` writes it) is `unit` and whose parameters
/// are `params`, in the store `dir`.
pub fn store_file(
    dir: &std::path::Path,
    unit: &str,
    params: &[(String, records::SymValue)],
) -> std::path::PathBuf {
    let mut name = unit.replace(['/', '\\'], "__");

    for (param, value) in params {
        let text = match value {
            records::SymValue::Bool(v) => v.to_string(),
            records::SymValue::Int(v) => v.to_string(),
            records::SymValue::String(v) => {
                String::from_utf8_lossy(v).replace(|c: char| !c.is_alphanumeric(), "_")
            }
            _ => String::new(),
        };

        name.push_str(&format!("({param}={text})"));
    }

    dir.join(format!("{name}.unit"))
}

/// The parameters the compiler loads `Runtime_Support` with under `options`: part of that
/// unit's key.
pub fn runtime_support_params(
    options: &super::Options,
) -> Vec<(
    crate::intern::Sym,
    crate::sema::value::Value,
    crate::types::TypeId,
)> {
    super::driver::runtime_support_params(options)
}
