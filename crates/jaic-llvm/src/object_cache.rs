//! Keeping the objects of a build's module units (`module_units.rs`) for the next build.
//!
//! **The key** of an object is a SHA-256 over:
//!
//! 1. *The unit's LLVM module as the optimizer is about to get it*, as bitcode. The module holds
//!    the unit's own functions, the exact bodies of the functions of other units it may inline
//!    (`available_externally`) and the constants they read, a declaration of everything else it
//!    names, and on each of those its linkage, visibility, storage class, section and attributes;
//!    the target triple and data layout; the module's assembly, flags and debug information. What
//!    a unit exports is the external linkage of its own symbols, and what it imports is the copies
//!    and declarations: there is no other list.
//! 2. *How it is compiled*: all of [`Options`] but the places files go to, the pass pipeline, and
//!    the CPU and features the target machine was made with (`"native"` is those of this machine).
//! 3. *What compiles it*: the version of LLVM, the file it was loaded from when it is a shared
//!    library, and the contents of the executable or library that holds this code, which also
//!    fixes the process-wide LLVM options (`machine::set_vectorizer_options`) and everything here
//!    that depends only on the target.
//!
//! **Why nothing else can affect the object.** The module is optimized from the bitcode that was
//! hashed, read back into a context of its own (`emit::emit_module`), whether or not objects are
//! kept. So whatever the bitcode does not say (the order of a value's uses, what else the program
//! holds, what a build had in memory) is not there for the optimizer to see, and a build with
//! nothing kept makes the object a later one finds. No whole-program summary is used: LLVM's
//! `ThinLTO` key has to list the facts such a summary gives each module (which symbols are live,
//! `dso_local`, only read, resolved to one definition), and here each is in the module's own IR
//! or does not exist. Its key also holds the hash of every module a unit imports from; here it is
//! the imported bodies, so an edit elsewhere in their module changes nothing.
//!
//! The objects do not belong to a state of the library, as the other entries of the cache do:
//! the key says all of what they were made from, so an edit to a library file leaves the objects
//! it did not change usable.
use std::path::Path;
use std::sync::Mutex;

use inkwell::targets::TargetMachine;
use jaic::sema::unit_cache::disk::{DiskStore, Kind, Written, remembered_stamp};
use jaic_native::{Codegen, ObjectCache, Options};
use sha2::{Digest, Sha256};

use crate::llvm_c;

/// Changes when what a key covers or what is kept under it does.
const FORMAT: &str = "jaic object 1";

/// The folder below the cache's that holds the objects' store. The store of what depends on the
/// library counts and removes only folders of its own.
const FOLDER: &str = "objects";

/// The state of the library objects are kept for: none, since a key says what it was made from.
const STATE: u64 = 0;

/// About how many bytes of objects a store may hold.
const LIMIT: u64 = 512 << 20;

/// The objects an earlier build kept, and those this one makes.
pub(crate) struct Objects {
    cache: ObjectCache,
    store: DiskStore,
    /// What compiles the modules (3 above).
    compiler: String,
    made: Mutex<Vec<(String, Vec<u8>)>>,
}

impl Objects {
    /// The objects `options` ask to keep. `None` when it asks for none, or when the LLVM that is
    /// loaded cannot be told from another.
    pub(crate) fn open(options: &Options) -> Option<Objects> {
        let cache = options.object_cache.clone()?;
        let library = match llvm_c::shared_library() {
            llvm_c::Llvm::InThisFile => 0,
            llvm_c::Llvm::File(path) => remembered_stamp(&cache.root, &path)?,
            llvm_c::Llvm::Unknown => return None,
        };
        let target = options
            .target
            .map_or_else(|| "host".to_string(), |t| t.to_string());
        let store = DiskStore::open(&cache.root.join(FOLDER), cache.build, &target, STATE, LIMIT)?;
        let compiler = format!(
            "{:016x} {:?} {library:016x}",
            cache.build,
            llvm_c::version()
        );

        Some(Objects {
            cache,
            store,
            compiler,
            made: Mutex::default(),
        })
    }

    /// The object kept under `key`.
    pub(crate) fn get(&self, key: &str) -> Option<&[u8]> {
        let found = self.store.get(Kind::Code, key).flatten();

        self.cache.count(found.is_some());
        found
    }

    /// Keeps `object` under `key`, to be written by [`Self::flush`].
    pub(crate) fn put(&self, key: String, object: Vec<u8>) {
        self.made
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((key, object));
    }

    /// Writes the objects this build made. A cache that cannot be written is one that is not
    /// there: the build is as good without it.
    pub(crate) fn flush(self) {
        let mut made = self
            .made
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        if made.is_empty() {
            return;
        }

        made.sort_unstable_by(|a, b| a.0.cmp(&b.0));

        let entries: Vec<Written<'_>> = made
            .iter()
            .map(|(key, object)| Written {
                kind: Kind::Code,
                key,
                payload: Some(object),
            })
            .collect();
        let _ = self.store.write(&entries, &[]);
    }

    /// The key of the object made from `bitcode` (see the module's documentation).
    pub(crate) fn key(
        &self,
        bitcode: &[u8],
        options: &Options,
        passes: &str,
        machine: &TargetMachine,
    ) -> String {
        key(
            &self.compiler,
            bitcode,
            options,
            passes,
            (
                &machine.get_cpu().to_string_lossy(),
                &machine.get_feature_string().to_string_lossy(),
            ),
        )
    }
}

fn key(
    compiler: &str,
    bitcode: &[u8],
    options: &Options,
    passes: &str,
    (cpu, features): (&str, &str),
) -> String {
    let mut hash = Sha256::new();

    #[expect(
        clippy::disallowed_methods,
        reason = "a length in the text of a key, not program data"
    )]
    // Each part after its length, so no two lists of parts are the same bytes.
    for part in [
        FORMAT.as_bytes(),
        compiler.as_bytes(),
        settings(options).as_bytes(),
        passes.as_bytes(),
        cpu.as_bytes(),
        features.as_bytes(),
        bitcode,
    ] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }

    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// All of `options` that can change an object, as text. It is what `Debug` prints of the whole of
/// them, so a new option is in the key without anyone adding it; the ones left out only say where
/// files are read and written.
fn settings(options: &Options) -> String {
    let compiled = Options {
        emit_ir: None,
        code_store: None,
        object_cache: None,
        codegen: Codegen {
            ir_after: None,
            bitcode_after: None,
            bitcode_before: None,
            ..options.codegen.clone()
        },
        ..options.clone()
    };

    format!("{compiled:?}")
}

/// Writes `object` at `path`.
pub(crate) fn write_object(path: &Path, object: &[u8]) -> Result<(), String> {
    std::fs::write(path, object).map_err(|e| {
        format!(
            "could not write `{}`: {}",
            path.display(),
            jaic::io_reason(&e)
        )
    })
}

#[cfg(test)]
mod tests {
    use jaic_native::{OptLevel, Sanitize};

    use super::*;

    fn of(compiler: &str, bitcode: &[u8], options: &Options, cpu: (&str, &str)) -> String {
        key(compiler, bitcode, options, "default<O2>", cpu)
    }

    /// Every input the key names changes it, one at a time.
    #[test]
    fn a_change_to_any_input_changes_the_key() {
        let options = Options::default();
        let cpu = ("x86-64", "");
        let base = of("a", b"module", &options, cpu);
        let mut others = vec![
            of("b", b"module", &options, cpu),
            of("a", b"modulf", &options, cpu),
            of("a", b"module", &options, ("x86-64-v3", "")),
            of("a", b"module", &options, ("x86-64", "+avx2")),
            key("a", b"module", &options, "default<O3>", cpu),
        ];
        let changes: [fn(&mut Options); 17] = [
            |o| o.opt_level = OptLevel::O3,
            |o| o.target = jaic::target::Target::parse("aarch64-unknown-linux-gnu").ok(),
            |o| o.debug_info = true,
            |o| o.sanitize = Sanitize::parse("address").expect("a sanitizer"),
            |o| o.cpu = Some("skylake".into()),
            |o| o.features = Some("+avx2".into()),
            |o| o.codegen.machine_level = Some(OptLevel::O1),
            |o| o.codegen.loop_unrolling = Some(false),
            |o| o.codegen.loop_vectorization = Some(false),
            |o| o.codegen.slp_vectorization = Some(false),
            |o| o.codegen.merge_functions = Some(true),
            |o| o.codegen.function_sections = Some(true),
            |o| o.codegen.disable_inlining = Some(true),
            |o| o.codegen.tail_calls = Some(false),
            |o| o.codegen.frame_pointers = Some(true),
            |o| o.codegen.no_red_zone = true,
            |o| o.codegen.macos_version = Some("12.0".into()),
        ];

        for change in changes {
            let mut changed = options.clone();

            change(&mut changed);
            others.push(of("a", b"module", &changed, cpu));
        }

        others.push(base);
        let count = others.len();

        others.sort_unstable();
        others.dedup();
        assert_eq!(others.len(), count, "two of the inputs share a key");
    }

    /// Where a build writes its files is no part of an object.
    #[test]
    fn the_places_of_files_do_not_change_the_key() {
        let options = Options::default();
        let mut elsewhere = options.clone();

        elsewhere.emit_ir = Some("x.ll".into());
        elsewhere.codegen.ir_after = Some("x.ll".into());
        elsewhere.object_cache = Some(ObjectCache::new("cache".into(), 1));
        assert_eq!(
            of("a", b"module", &options, ("", "")),
            of("a", b"module", &elsewhere, ("", ""))
        );
    }

    /// A part cannot run into the next one.
    #[test]
    fn parts_are_told_apart() {
        let options = Options::default();

        assert_ne!(
            of("a", b"m", &options, ("xy", "")),
            of("a", b"m", &options, ("x", "y"))
        );
    }
}
