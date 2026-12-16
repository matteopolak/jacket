//! Symbolic keys: hashes of what a function is, not of where it was numbered
//! ([module cache](../../../../docs/compiler/module-cache.md#the-jaic-abi)).
//!
//! `FuncId`, `ProcId` and `TypeId` follow the order the compiler happens to meet things in, and
//! a cache hit changes that order. A function's key is built from its module, the file it is
//! written in (relative to the module's entry folder, so a checkout moved elsewhere builds the
//! same names), its position in that file, its name and, for a polymorphic instance, its
//! number among the instances of the same procedure.
use std::hash::Hasher;

use super::{Compiler, ProcId};
use crate::fxhash::FxHasher;
use crate::source::{FileId, Span};

/// Mixes the parts of a key. A tag first, so keys of different kinds never meet.
pub(in crate::sema) struct KeyBuilder(FxHasher);

impl KeyBuilder {
    pub(in crate::sema) fn new(tag: &str) -> Self {
        let mut b = Self(FxHasher::default());

        b.text(tag);
        b
    }

    pub(in crate::sema) fn text(&mut self, text: &str) -> &mut Self {
        self.0.write(text.as_bytes());
        self.0.write_u8(0xff);
        self
    }

    pub(in crate::sema) fn number(&mut self, n: u64) -> &mut Self {
        self.0.write_u64(n);
        self
    }

    pub(in crate::sema) fn finish(&self) -> u64 {
        self.0.finish()
    }
}

impl Compiler {
    /// A key for `file` as the module it belongs to sees it: the module's name and the path
    /// below the folder of the module's entry file (the file name alone when it is not below
    /// it). Worked out once per file.
    fn file_key(&mut self, file: FileId) -> u64 {
        let at = file.0 as usize;

        if let Some(&Some(key)) = self.meta.file_keys.get(at) {
            return key;
        }

        let info = self.src.files.iter().find(|f| f.id == file);
        let module = info.map(|f| &self.ns.modules[f.module.0 as usize]);
        let path = self
            .src
            .sources
            .try_get(file)
            .map(|f| f.path.to_path())
            .unwrap_or_default();
        let relative = match module
            .and_then(|m| m.path.as_deref())
            .and_then(std::path::Path::parent)
            .and_then(|dir| path.strip_prefix(dir).ok())
        {
            Some(below) => below.to_string_lossy().replace('\\', "/"),
            None => path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        };
        let key = KeyBuilder::new("file")
            .text(module.map_or("", |m| m.name.as_str()))
            .text(&relative)
            .finish();

        if self.meta.file_keys.len() <= at {
            self.meta.file_keys.resize(at + 1, None);
        }

        self.meta.file_keys[at] = Some(key);
        key
    }

    /// The key of code written at `span` that has no procedure of its own: compile-time
    /// thunks, compiler-made initializers.
    pub(in crate::sema) fn span_key(&mut self, tag: &str, span: Span) -> u64 {
        let file = self.file_key(span.file);

        KeyBuilder::new(tag)
            .number(file)
            .number(u64::from(span.start))
            .finish()
    }

    /// The key of procedure `id`'s function.
    pub(in crate::sema) fn proc_key(&mut self, id: ProcId) -> u64 {
        let (span, name, instance, generic) = {
            let p = self.proc(id);

            (p.span, p.name, p.instance_number, p.generic)
        };
        let mut key = KeyBuilder::new("proc");

        key.number(self.span_key("at", span))
            .text(name.as_str())
            .number(u64::from(instance));

        if let Some(generic) = generic {
            let span = self.proc(generic).span;

            key.number(self.span_key("generic", span));
        }

        key.finish()
    }
}
