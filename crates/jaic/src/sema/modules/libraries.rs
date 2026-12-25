//! Where an import of a library that jacket builds (`Extensions/Bindings/<Name>`) is found.
use std::path::{Path, PathBuf};

use super::filesystem::{FileSystem, find_module_in, modules_in};
use super::library_help::library_of;
use crate::sema::Options;
use crate::target::Target;

/// What decides which copy of a library a program gets.
///
/// ```ignore
/// let entry = Libraries::new(&options).find(&NativeFs, "Extensions/Bindings/LZ4", folder);
/// ```
pub struct Libraries<'a> {
    /// The project's builds, and the libraries it asks for a version of.
    pub bindings: &'a jacket_config::bindings::Roots,
    /// The standard library; what the installation ships is beside it.
    pub stdlib: Option<&'a Path>,
    pub target: Target,
}

impl<'a> Libraries<'a> {
    pub fn new(options: &'a Options) -> Libraries<'a> {
        Libraries {
            bindings: &options.bindings,
            stdlib: options.stdlib_root(),
            target: options.target(),
        }
    }

    /// The entry file of the library module `name`: the project's build for the target, else the installation's, else
    /// the declarations of the default version, which serve every target. A library the project asks for a version of
    /// is only its own build, and a build for another target is never used.
    pub fn find(&self, fs: &dyn FileSystem, name: &str, from_dir: &Path) -> Option<PathBuf> {
        let library = library_of(name)?;
        let built: Vec<PathBuf> = self.built().collect();

        find_module_in(fs, &built, &[], name, from_dir).or_else(|| {
            let mut pinned = self.bindings.pinned.iter();

            if pinned.any(|name| name.eq_ignore_ascii_case(library)) {
                return None;
            }

            let shipped: Vec<PathBuf> = self.shipped().collect();

            find_module_in(fs, &shipped, &[], name, from_dir)
        })
    }

    /// Every folder a library of this program can be in.
    pub fn folders(&self) -> impl Iterator<Item = PathBuf> {
        self.built().chain(self.shipped())
    }

    /// What decides the answers of [`Self::find`], as text: the project's builds, what it asks for a version of, and the
    /// libraries the installation holds. It is part of the key of what is kept of a module that may import one.
    pub(in crate::sema) fn state(&self, fs: &dyn FileSystem) -> String {
        let built: Vec<PathBuf> = self.built().collect();
        let shipped: Vec<Vec<String>> = self
            .shipped()
            .map(|dir| modules_in(fs, &dir.join("Extensions/Bindings")))
            .collect();

        format!("{built:?} {:?} {shipped:?}", self.bindings.pinned)
    }

    fn built(&self) -> impl Iterator<Item = PathBuf> {
        let platform = self.target.bindings_platform();

        self.bindings
            .built
            .iter()
            .filter(move |(at, _)| Some(at) == platform.as_ref())
            .map(|(_, dir)| dir.clone())
    }

    fn shipped(&self) -> impl Iterator<Item = PathBuf> {
        let own = self
            .stdlib
            .and_then(|stdlib| crate::project::shipped_bindings_dir(stdlib, self.target));

        own.into_iter()
            .chain(self.stdlib.and_then(crate::project::default_bindings_dir))
    }
}
