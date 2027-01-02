//! What `jacket debug` needs to know of a program it has built: its types, and which of them each
//! variable has. A debugger of the running program reads names and addresses from the debug
//! information, where two types may share a name; here a variable has its own type.
//!
//! The file is written only when `JAIC_DEBUG_TYPES` names a folder, and is named by the path the
//! executable is written to. It is written with the objects, so a program that its metaprogram
//! links or edits afterwards has it too. Whoever names the folder empties it before a build, so
//! that no table of an earlier one is read.
use std::hash::Hasher;
use std::path::{Path, PathBuf};

use crate::fingerprint::Fingerprint;
use crate::ir::{DebugType, Program};

/// A variable of a procedure, or a global.
#[derive(Clone, Debug, PartialEq, Eq, jaic_codec::Codec)]
pub struct Variable {
    pub name: String,
    /// A key of [`Table::types`].
    pub ty: u32,
    /// The line that declares it.
    pub line: u32,
    /// A parameter, which has its value from the start.
    pub parameter: bool,
    /// A `using` takes its members, which expressions then find by their own names.
    pub lends: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, jaic_codec::Codec)]
pub struct Procedure {
    /// As written: polymorph instances share it.
    pub name: String,
    /// An index into [`Table::files`].
    pub file: u32,
    pub line: u32,
    pub variables: Vec<Variable>,
}

#[derive(Clone, Debug, Default, jaic_codec::Codec)]
pub struct Table {
    pub files: Vec<String>,
    pub types: Vec<(u32, DebugType)>,
    pub procedures: Vec<Procedure>,
    pub globals: Vec<Variable>,
}

/// Where the table of `executable` is kept in `folder`.
fn path_in(folder: &Path, executable: &Path) -> PathBuf {
    let executable = std::path::absolute(executable).unwrap_or_else(|_| executable.to_path_buf());
    let mut fingerprint = Fingerprint::new("jai debug table 2");

    fingerprint.write(executable.as_os_str().as_encoded_bytes());

    folder.join(format!("{:032x}.types", fingerprint.finish128()))
}

impl Table {
    /// The table of `program`, whose debug types have been collected.
    pub fn of(program: &Program) -> Self {
        let procedures = program
            .funcs
            .iter()
            .flatten()
            .filter_map(|f| f.debug.as_deref())
            .map(|debug| Procedure {
                name: debug.name.clone(),
                file: debug.file,
                line: debug.line,
                variables: debug
                    .vars
                    .iter()
                    .map(|v| Variable {
                        name: v.name.clone(),
                        ty: v.ty,
                        line: v.line,
                        parameter: v.arg > 0,
                        lends: v.lends,
                    })
                    .collect(),
            })
            .collect();
        let globals = program
            .debug_globals
            .iter()
            .map(|g| Variable {
                name: g.name.clone(),
                ty: g.ty,
                line: g.line,
                parameter: false,
                lends: false,
            })
            .collect();
        let mut types: Vec<(u32, DebugType)> = program
            .debug_types
            .iter()
            .map(|(&key, ty)| (key, ty.clone()))
            .collect();

        types.sort_by_key(|&(key, _)| key);

        Self {
            files: program.file_paths.clone(),
            types,
            procedures,
            globals,
        }
    }

    /// Writes the table of `program`, built as `executable`, into `folder`.
    ///
    /// # Errors
    /// The folder cannot be written.
    pub fn write(program: &Program, executable: &Path, folder: &Path) -> Result<(), String> {
        let path = path_in(folder, executable);
        let mut bytes = Vec::new();

        jaic_codec::Encode::encode(&Self::of(program), &mut bytes);
        std::fs::create_dir_all(folder)
            .and_then(|()| std::fs::write(&path, bytes))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))
    }

    /// The table written for the build of `executable`.
    ///
    /// # Errors
    /// There is none in `folder`, or it was not written by this compiler.
    pub fn read(executable: &Path, folder: &Path) -> Result<Self, String> {
        let path = path_in(folder, executable);
        let stale = || {
            format!(
                "there is no type information for {}: rebuild it, with a jaic of the same release as jacket",
                executable.display()
            )
        };
        let bytes = std::fs::read(path).map_err(|_| stale())?;
        let mut reader = jaic_codec::Reader::new(&bytes);

        jaic_codec::Decode::decode(&mut reader).ok_or_else(stale)
    }
}
