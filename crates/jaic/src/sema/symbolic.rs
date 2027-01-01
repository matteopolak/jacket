//! Symbolic keys: hashes of what a function is, not of where it was numbered
//! (module cache (`crates/jaic/src/sema/unit_cache/mod.rs`)).
//!
//! `FuncId`, `ProcId` and `TypeId` follow the order the compiler happens to meet things in, and
//! a cache hit changes that order. A function's key is built from its module, the file it is
//! written in (relative to the module's entry folder, so a checkout moved elsewhere builds the
//! same names), its position in that file, its name and, for a polymorphic instance, its
//! number among the instances of the same procedure.
//!
//! A position moves with every edit above it. A build whose objects are kept from one edit to the
//! next names its functions again without positions once the program is whole
//! (`name_functions_without_positions`).
use std::hash::Hasher;

use super::{Compiler, InstanceKeyValue, ProcId, TypeId, Value};
use crate::fxhash::FxHasher;
use crate::source::{FileId, Span};
use crate::types::{ArrayKind, TypeKind};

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

    /// Adds `bytes` as they are, after their length: two runs of bytes that are not text (a
    /// constant's image) never meet, as they would through a lossy conversion to text.
    pub(in crate::sema) fn bytes(&mut self, bytes: &[u8]) -> &mut Self {
        self.0.write_u64(bytes.len() as u64);
        self.0.write(bytes);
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
    /// A key for `file` as the module it belongs to sees it: which module that is and the path
    /// below the folder of the module's entry file (the file name alone when it is not below
    /// it). A module of the library is told by its place there, as its name is the one the first
    /// import to need it wrote. Worked out once per file.
    fn file_key(&mut self, file: FileId) -> u64 {
        let at = file.0 as usize;

        if let Some(&Some(key)) = self.meta.file_keys.get(at) {
            return key;
        }

        // A type or procedure the compiler makes is written in no file.
        if self.src.sources.try_get(file).is_none() {
            return KeyBuilder::new("no file").finish();
        }

        let info = self.src.file_info(file);
        let module = info.map(|f| &self.ns.modules[f.module.0 as usize]);
        let path = self
            .src
            .sources
            .try_get(file)
            .map_or_default(|f| f.path.to_path());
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
        let place = module
            .and_then(|m| m.path.as_deref())
            .and_then(|entry| entry.strip_prefix(self.options.stdlib_root()?).ok())
            .map(|below| below.to_string_lossy().replace('\\', "/"));
        let module = place
            .as_deref()
            .unwrap_or_else(|| module.map_or("", |m| m.name.as_str()));
        let key = KeyBuilder::new("file")
            .text(module)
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
        let start = if self.meta.without_positions {
            0
        } else {
            span.start
        };

        KeyBuilder::new(tag)
            .number(file)
            .number(u64::from(start))
            .finish()
    }

    /// The number an instance of a polymorphic procedure goes by: a hash of the types and values
    /// it was made for, so it is the same whichever instances were made before it.
    pub(in crate::sema) fn instance_hash(&mut self, key: &[InstanceKeyValue]) -> u64 {
        let mut b = KeyBuilder::new("instance");

        for argument in key {
            let ty = self.type_key(argument.ty);

            b.number(ty);
            self.value_key(&mut b, &argument.value);
        }

        b.finish()
    }

    /// A hash of what the type is: its shape for a structural type, its declaration and
    /// arguments for a nominal one.
    pub fn type_key(&mut self, ty: TypeId) -> u64 {
        if let Some(&key) = self.meta.type_keys.get(&ty) {
            return key;
        }

        let key = self.make_type_key(ty);

        self.meta.type_keys.insert(ty, key);
        key
    }

    fn make_type_key(&mut self, ty: TypeId) -> u64 {
        let mut b = KeyBuilder::new("type");

        match self.ty.types.kind(ty).clone() {
            TypeKind::Pointer(to) => {
                let to = self.type_key(to);

                b.text("pointer").number(to);
            }
            TypeKind::Array {
                elem,
                kind,
            } => {
                let elem = self.type_key(elem);

                b.text("array").number(elem);

                match kind {
                    ArrayKind::Fixed(n) => b.text("fixed").number(n),
                    ArrayKind::View => b.text("view"),
                    ArrayKind::Resizable => b.text("resizable"),
                };
            }
            TypeKind::Proc(p) => {
                b.text("proc");

                for &q in &p.params {
                    let k = self.type_key(q);

                    b.number(k);
                }

                b.text("returns");

                for &r in &p.returns {
                    let k = self.type_key(r);

                    b.number(k);
                }

                b.number(p.variadic.map_or(0, |v| v as u64 + 1))
                    .number(u64::from(p.c_varargs))
                    .number(u64::from(p.c_call))
                    .number(u64::from(p.no_context))
                    .number(u64::from(p.non_pod_return))
                    .number(u64::from(p.cpp_method));
            }
            TypeKind::Struct(id) => {
                let info = self.ty.types.struct_info(id);
                let (name, span, args) = (info.name, info.span, info.poly_args.clone());
                let at = self.span_key("struct", span);

                b.text("struct").text(name.as_str()).number(at);

                for value in args.iter() {
                    self.value_key(&mut b, value);
                }
            }
            TypeKind::Enum(id) => {
                let info = self.ty.types.enum_info(id);
                let (name, span) = (info.name, info.span);
                let at = self.span_key("enum", span);

                b.text("enum").text(name.as_str()).number(at);
            }
            TypeKind::Distinct(id) => {
                let info = self.ty.types.distincts[id.0 as usize].clone();
                let base = self.type_key(info.base);

                b.text("distinct").text(info.name.as_str()).number(base);
            }
            TypeKind::PolyStruct {
                name, ..
            } => {
                b.text("poly_struct").text(name.as_str());
            }
            other => {
                b.text(&format!("{other:?}"));
            }
        }

        b.finish()
    }

    /// Mixes `value` into `b` by what it holds. A pointer inside an aggregate is mixed in by
    /// what it points at, not by the number of the global or function.
    fn value_key(&mut self, b: &mut KeyBuilder, value: &Value) {
        match value {
            Value::Int(v) => {
                b.text("int").number(*v as u64).number((*v >> 64) as u64);
            }
            Value::Float(v) => {
                b.text("float")
                    .number(v.value().to_bits())
                    .number(u64::from(
                        v.precision() == crate::lexer::FloatLiteralPrecision::Float64,
                    ));

                if let Some(readings) = v.readings() {
                    b.bytes(readings.as_flattened());
                }
            }
            Value::Bool(v) => {
                b.text("bool").number(u64::from(*v));
            }
            Value::String(v) => {
                b.text("string").bytes(v);
            }
            Value::Type(t) => {
                let k = self.type_key(*t);

                b.text("type").number(k);
            }
            Value::Null => {
                b.text("null");
            }
            Value::Void => {
                b.text("void");
            }
            Value::Proc(p) => {
                let k = self.proc_key(*p);

                b.text("proc").number(k);
            }
            Value::Bytes(a) => {
                b.text("bytes").bytes(&a.bytes);
                self.relocs_key(b, &a.relocs, &mut Vec::new());
            }
            Value::Code(_) => {
                b.text("code");
            }
            Value::Scope(_) => {
                b.text("scope");
            }
        }
    }

    /// Adds what the relocations `relocs` point at to `b`: a global by its size, contents and
    /// own relocations (followed through, so a view's key reaches its strings), a function by its
    /// name, a foreign by its symbol. Never a number: the program hands those out in another order
    /// when a build takes kept bodies. `open` holds the globals being followed, so a cycle ends
    /// at its depth.
    fn relocs_key(&mut self, b: &mut KeyBuilder, relocs: &[crate::ir::Reloc], open: &mut Vec<u32>) {
        for r in relocs {
            b.number(r.offset).number(r.addend as u64);

            match r.target {
                crate::ir::RelocTarget::Global(g) => {
                    if let Some(depth) = open.iter().position(|&o| o == g.0) {
                        b.text("cycle").number(depth as u64);
                        continue;
                    }

                    let global = &self.out.program.globals[g.0 as usize];
                    let (size, init, inner) =
                        (global.size, global.init.clone(), global.relocs.clone());

                    b.text("global").number(size).bytes(&init);
                    open.push(g.0);
                    self.relocs_key(b, &inner, open);
                    open.pop();
                    b.text("end");
                }
                crate::ir::RelocTarget::Func(f) => {
                    let name = self.out.program.funcs[f.0 as usize]
                        .as_ref()
                        .map_or("", |f| f.name.as_str());

                    b.text("func").text(name);
                }
                crate::ir::RelocTarget::Foreign(f) => {
                    let symbol = &self.out.program.foreigns[f.0 as usize].symbol;

                    b.text("foreign").text(symbol);
                }
            }
        }
    }

    /// The key of procedure `id`'s function.
    pub(in crate::sema) fn proc_key(&mut self, id: ProcId) -> u64 {
        let (span, name, generic) = {
            let p = self.proc(id);

            (p.span, p.name, p.generic)
        };
        let instance = self.instance_of(id);
        let mut key = KeyBuilder::new("proc");

        key.number(self.span_key("at", span))
            .text(name.as_str())
            .number(instance);

        if let Some(generic) = generic {
            let span = self.proc(generic).span;

            key.number(self.span_key("generic", span));
        }

        key.finish()
    }

    /// `ProcInfo::instance_hash`, made again without source positions while keys are made that
    /// way.
    fn instance_of(&mut self, id: ProcId) -> u64 {
        let p = self.proc(id);
        let recorded = p.instance_hash;

        if !self.meta.without_positions {
            return recorded;
        }

        let arguments = p.generic.and_then(|generic| {
            self.proc(generic)
                .instances
                .iter()
                .find_map(|(key, &made)| (made == id).then(|| key.clone()))
        });

        arguments.map_or(recorded, |key| self.instance_hash(&key))
    }

    /// Names the program's functions by what they are and not where in their file they are
    /// written, so an edit that moves a declaration renames neither it nor what is below it: the
    /// object of a module that only calls them stays what it was (`jaic-llvm`'s module units).
    /// The globals that point at functions are named again after them.
    ///
    /// Functions alike in all of that (overloads, local procedures of one name in one file) are
    /// numbered in the order they are written in. Call it once only the code the program keeps is
    /// left: a function that is dropped later would have counted.
    pub(in crate::sema) fn name_functions_without_positions(&mut self) {
        // Types' keys are kept, and the ones made here are others.
        let keys = std::mem::take(&mut self.meta.type_keys);

        self.meta.without_positions = true;

        let initializers: super::HashMap<crate::ir::FuncId, TypeId> = self
            .ty
            .initializers
            .iter()
            .map(|(&ty, &func)| (func, ty))
            .collect();
        // Each function's key without its position, what orders the ones that share it, and it.
        let mut named: Vec<(u64, (u32, u64), usize)> = Vec::new();

        for i in 0..self.out.program.funcs.len() {
            let Some(func) = &self.out.program.funcs[i] else {
                continue;
            };
            let id = crate::ir::FuncId(i as u32);
            let old = self.out.program.func_keys[i];
            let (key, at) = if let Some(&proc) = self.pr.func_procs.get(&id) {
                let p = self.proc(proc);
                let (name, at) = (p.name, p.span.start);

                if p.bindings.is_some() {
                    let hash = self.instance_of(proc);

                    if let Some(func) = &mut self.out.program.funcs[i] {
                        func.name = format!("{name}#{}", hash as u32);
                    }
                }

                (self.proc_key(proc), at)
            } else {
                let mut b = KeyBuilder::new("made");

                b.text(func.display_name());

                if let Some(&ty) = initializers.get(&id) {
                    let ty = self.type_key(ty);

                    b.number(ty);
                }

                (b.finish(), 0)
            };

            named.push((key, (at, old), i));
        }

        self.meta.without_positions = false;
        self.meta.type_keys = keys;
        named.sort_unstable();
        self.out.program.rename_funcs(
            named
                .chunk_by(|a, b| a.0 == b.0)
                .flat_map(|alike| {
                    alike.iter().enumerate().map(|(n, &(key, _, i))| {
                        let key = KeyBuilder::new("nth").number(key).number(n as u64).finish();

                        (i, key)
                    })
                })
                .collect(),
        );
    }
}
