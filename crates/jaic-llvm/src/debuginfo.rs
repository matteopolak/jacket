//! Native debug information (DWARF; CodeView-ready) for lowered programs.
//!
//! The IR carries what a debugger needs: `Inst::Loc` line markers (with a lexical scope),
//! an optional `ir::FuncDebug` side table per function (named variables and scopes) and
//! `Program::debug_types` (Jai type layouts). This module turns them into LLVM debug
//! metadata: one compile unit per module (so split codegen units each describe their own
//! functions), a `DISubprogram` per defined function, `DILexicalBlock`s for scopes,
//! `#dbg_declare` records for variables and a debug location on every instruction.
//!
//! inkwell's debug-info wrappers cannot build forward-declared (replaceable) struct types
//! and return dangling handles for LLVM 19+ debug records, so this module talks to the
//! LLVM-C `DIBuilder` API directly; the unsafe calls are confined to the `raw` helpers.
//! See `docs/native/debug-info.md`.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use inkwell::basic_block::BasicBlock;
use inkwell::builder::Builder;
use inkwell::context::{AsContextRef, Context};
use inkwell::llvm_sys::debuginfo as di;
use inkwell::llvm_sys::prelude::{LLVMDIBuilderRef, LLVMMetadataRef};
use inkwell::module::{FlagBehavior, Module};
use inkwell::values::{AsValueRef, BasicValueEnum, FunctionValue, GlobalValue, PointerValue};
use jaic::fxhash::HashMap;
use jaic::ir::{DebugGlobal, DebugTypeKind, Func, Inst, Program, Term, Val};
use jaic_native::codeview_names::codeview_name;

type Md = LLVMMetadataRef;

/// Which debug format the target's tools read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DebugFormat {
    /// DWARF version 4 (Apple) or 5.
    Dwarf(u32),
    /// Windows PDB-style `CodeView` (`-windows-msvc` targets).
    CodeView,
}

impl DebugFormat {
    pub(crate) fn for_target(target: jaic::target::Target) -> Self {
        if target.is_windows() && target.abi == jaic::target::TargetAbi::Msvc {
            DebugFormat::CodeView
        } else if target.is_apple() {
            DebugFormat::Dwarf(4)
        } else {
            DebugFormat::Dwarf(5)
        }
    }
}

// DWARF constants.
const DW_TAG_STRUCTURE_TYPE: u32 = 0x13;

const DW_TAG_UNION_TYPE: u32 = 0x17;
const DW_ATE_BOOLEAN: u32 = 0x02;
const DW_ATE_FLOAT: u32 = 0x04;
const DW_ATE_SIGNED: u32 = 0x05;
const DW_ATE_UNSIGNED: u32 = 0x07;
const DW_ATE_UNSIGNED_CHAR: u32 = 0x08;
const DW_OP_DEREF: u64 = 0x06;

/// Thin wrappers over the LLVM-C `DIBuilder` functions this module uses.
mod raw {
    use std::ffi::c_char;

    use super::{
        AsContextRef, AsValueRef, BasicBlock, Builder, Context, FunctionValue, GlobalValue,
        LLVMDIBuilderRef, Md, Module, PointerValue, di,
    };

    fn s(text: &str) -> (*const c_char, usize) {
        (text.as_ptr().cast::<c_char>(), text.len())
    }

    pub(super) fn file(b: LLVMDIBuilderRef, name: &str, dir: &str) -> Md {
        let (n, nl) = s(name);
        let (d, dl) = s(dir);

        // SAFETY: `b` is a live DIBuilder; the name and directory are (pointer, length) pairs that
        // LLVM copies, so they need no terminator and may be dropped after the call.
        unsafe { di::LLVMDIBuilderCreateFile(b, n, nl, d, dl) }
    }

    pub(super) fn compile_unit(b: LLVMDIBuilderRef, file: Md, optimized: bool) -> Md {
        let (p, pl) = s("jaic");
        let empty = s("");

        // SAFETY: `b` is a live DIBuilder and `file` its file metadata; the producer and the empty
        // strings are (pointer, length) pairs that LLVM copies.
        unsafe {
            di::LLVMDIBuilderCreateCompileUnit(
                b,
                di::LLVMDWARFSourceLanguage::LLVMDWARFSourceLanguageC99,
                file,
                p,
                pl,
                optimized as i32,
                empty.0,
                0,
                0,
                empty.0,
                0,
                di::LLVMDWARFEmissionKind::LLVMDWARFEmissionKindFull,
                0,
                0,
                0,
                empty.0,
                0,
                empty.0,
                0,
            )
        }
    }

    /// What `function` describes.
    #[derive(Clone, Copy)]
    pub(super) struct FunctionDesc<'a> {
        pub file: Md,
        pub name: &'a str,
        pub linkage: &'a str,
        pub line: u32,
        pub ty: Md,
        pub local: bool,
        pub optimized: bool,
    }

    pub(super) fn function(b: LLVMDIBuilderRef, desc: &FunctionDesc) -> Md {
        let FunctionDesc {
            file,
            name,
            linkage,
            line,
            ty,
            local,
            optimized,
        } = *desc;
        let (n, nl) = s(name);
        let (l, ll) = s(linkage);

        // SAFETY: `b`, `file` and `ty` are live metadata of one builder; the name and linkage name
        // are (pointer, length) pairs that LLVM copies.
        unsafe {
            di::LLVMDIBuilderCreateFunction(
                b,
                file,
                n,
                nl,
                l,
                ll,
                file,
                line,
                ty,
                local as i32,
                1,
                line,
                di::LLVMDIFlagPrototyped,
                optimized as i32,
            )
        }
    }

    pub(super) fn subroutine_type(b: LLVMDIBuilderRef, file: Md) -> Md {
        let mut params: [Md; 1] = [std::ptr::null_mut()];
        // SAFETY: `b` and `file` are live; `params` is one null entry (an unspecified return type)
        // that outlives the call.
        unsafe { di::LLVMDIBuilderCreateSubroutineType(b, file, params.as_mut_ptr(), 1, 0) }
    }

    pub(super) fn lexical_block(
        b: LLVMDIBuilderRef,
        scope: Md,
        file: Md,
        line: u32,
        col: u32,
    ) -> Md {
        // SAFETY: `b`, `scope` and `file` are live metadata of one builder.
        unsafe { di::LLVMDIBuilderCreateLexicalBlock(b, scope, file, line, col) }
    }

    pub(super) fn location(ctx: &Context, line: u32, col: u32, scope: Md) -> Md {
        // SAFETY: `ctx` is the context the module was created in and `scope` is live metadata of
        // it; the inlined-at location is null (none).
        unsafe {
            di::LLVMDIBuilderCreateDebugLocation(
                ctx.as_ctx_ref(),
                line,
                col,
                scope,
                std::ptr::null_mut(),
            )
        }
    }

    pub(super) fn set_location(builder: &Builder, loc: Md) {
        // SAFETY: `builder` is a live builder and `loc` is debug-location metadata of its context.
        unsafe { inkwell::llvm_sys::core::LLVMSetCurrentDebugLocation2(builder.as_mut_ptr(), loc) }
    }

    pub(super) fn set_subprogram(function: FunctionValue, sp: Md) {
        // SAFETY: `function` is a live function and `sp` the subprogram metadata of the module's
        // builder.
        unsafe { di::LLVMSetSubprogram(function.as_value_ref(), sp) }
    }

    pub(super) fn basic(b: LLVMDIBuilderRef, name: &str, bits: u64, encoding: u32) -> Md {
        let (n, nl) = s(name);
        // SAFETY: `b` is a live DIBuilder; the name is a (pointer, length) pair that LLVM copies.
        unsafe { di::LLVMDIBuilderCreateBasicType(b, n, nl, bits, encoding, 0) }
    }

    pub(super) fn pointer(b: LLVMDIBuilderRef, pointee: Md, name: &str) -> Md {
        let (n, nl) = s(name);
        // SAFETY: `b` is a live DIBuilder and `pointee` its metadata; the name is a (pointer,
        // length) pair that LLVM copies.
        unsafe { di::LLVMDIBuilderCreatePointerType(b, pointee, 64, 0, 0, n, nl) }
    }

    pub(super) fn typedef(b: LLVMDIBuilderRef, ty: Md, name: &str, file: Md, scope: Md) -> Md {
        let (n, nl) = s(name);
        // SAFETY: `b`, `ty`, `file` and `scope` are live metadata of one builder; the name is a
        // (pointer, length) pair that LLVM copies.
        unsafe { di::LLVMDIBuilderCreateTypedef(b, ty, n, nl, file, 0, scope, 0) }
    }

    /// The scope a piece of metadata belongs to and the file it is declared in.
    #[derive(Clone, Copy)]
    pub(super) struct Place {
        pub scope: Md,
        pub file: Md,
    }

    /// A type's size and alignment, in bits.
    #[derive(Clone, Copy)]
    pub(super) struct Layout {
        pub bits: u64,
        pub align_bits: u32,
    }

    /// What `global_variable` describes.
    #[derive(Clone, Copy)]
    pub(super) struct GlobalVar<'a> {
        pub place: Place,
        pub name: &'a str,
        pub linkage: &'a str,
        pub line: u32,
        pub ty: Md,
        pub local: bool,
        pub expr: Md,
    }

    pub(super) fn forward_struct(
        b: LLVMDIBuilderRef,
        tag: u32,
        place: Place,
        name: &str,
        layout: Layout,
    ) -> Md {
        let Place {
            scope,
            file,
        } = place;
        let Layout {
            bits,
            align_bits,
        } = layout;
        let (n, nl) = s(name);
        let empty = s("");

        // SAFETY: `b`, `scope` and `file` are live metadata of one builder; the name and the empty
        // identifier are (pointer, length) pairs that LLVM copies.
        unsafe {
            di::LLVMDIBuilderCreateReplaceableCompositeType(
                b, tag, n, nl, scope, file, 0, 0, bits, align_bits, 0, empty.0, 0,
            )
        }
    }

    pub(super) fn member(
        b: LLVMDIBuilderRef,
        place: Place,
        name: &str,
        layout: Layout,
        offset_bits: u64,
        ty: Md,
    ) -> Md {
        let Place {
            scope,
            file,
        } = place;
        let Layout {
            bits,
            align_bits,
        } = layout;
        let (n, nl) = s(name);

        // SAFETY: `b`, `scope`, `file` and `ty` are live metadata of one builder; the name is a
        // (pointer, length) pair that LLVM copies.
        unsafe {
            di::LLVMDIBuilderCreateMemberType(
                b,
                scope,
                n,
                nl,
                file,
                0,
                bits,
                align_bits,
                offset_bits,
                0,
                ty,
            )
        }
    }

    pub(super) fn composite(
        b: LLVMDIBuilderRef,
        union: bool,
        place: Place,
        name: &str,
        layout: Layout,
        members: &mut [Md],
    ) -> Md {
        let Place {
            scope,
            file,
        } = place;
        let Layout {
            bits,
            align_bits,
        } = layout;
        let (n, nl) = s(name);
        let empty = s("");
        let count = members.len() as u32;

        // SAFETY: `b`, `scope` and `file` are live metadata of one builder, and `members` is a live
        // array of its member metadata whose length is passed as the count; the name and identifier
        // are (pointer, length) pairs that LLVM copies.
        unsafe {
            if union {
                di::LLVMDIBuilderCreateUnionType(
                    b,
                    scope,
                    n,
                    nl,
                    file,
                    0,
                    bits,
                    align_bits,
                    0,
                    members.as_mut_ptr(),
                    count,
                    0,
                    empty.0,
                    0,
                )
            } else {
                di::LLVMDIBuilderCreateStructType(
                    b,
                    scope,
                    n,
                    nl,
                    file,
                    0,
                    bits,
                    align_bits,
                    0,
                    std::ptr::null_mut(),
                    members.as_mut_ptr(),
                    count,
                    0,
                    std::ptr::null_mut(),
                    empty.0,
                    0,
                )
            }
        }
    }

    pub(super) fn replace(temp: Md, real: Md) {
        // SAFETY: `temp` is a replaceable forward declaration from `forward_struct` and `real` the
        // finished type of the same builder.
        unsafe { di::LLVMMetadataReplaceAllUsesWith(temp, real) }
    }

    pub(super) fn array(
        b: LLVMDIBuilderRef,
        elem: Md,
        count: u64,
        bits: u64,
        align_bits: u32,
    ) -> Md {
        // SAFETY: `b` and `elem` are live; the subrange and the one-element array of it outlive the
        // call.
        unsafe {
            let mut sub = [di::LLVMDIBuilderGetOrCreateSubrange(b, 0, count as i64)];
            di::LLVMDIBuilderCreateArrayType(b, bits, align_bits, elem, sub.as_mut_ptr(), 1)
        }
    }

    pub(super) fn enumeration(
        b: LLVMDIBuilderRef,
        place: Place,
        name: &str,
        layout: Layout,
        members: &[(String, i64)],
        base: Md,
        unsigned: bool,
    ) -> Md {
        let Place {
            scope,
            file,
        } = place;
        let Layout {
            bits,
            align_bits,
        } = layout;
        let mut elements: Vec<Md> = members
            .iter()
            .map(|(m, v)| {
                let (n, nl) = s(m);
                // SAFETY: `b` is a live DIBuilder; the enumerator name is a (pointer, length) pair
                // that LLVM copies.
                unsafe { di::LLVMDIBuilderCreateEnumerator(b, n, nl, *v, unsigned as i32) }
            })
            .collect();
        let (n, nl) = s(name);

        // SAFETY: `b`, `scope`, `file` and `base` are live metadata of one builder, and `elements`
        // is a live array of enumerator metadata whose length is passed as the count; the name is a
        // (pointer, length) pair that LLVM copies.
        unsafe {
            di::LLVMDIBuilderCreateEnumerationType(
                b,
                scope,
                n,
                nl,
                file,
                0,
                bits,
                align_bits,
                elements.as_mut_ptr(),
                elements.len() as u32,
                base,
            )
        }
    }

    pub(super) fn expression(b: LLVMDIBuilderRef, ops: &mut [u64]) -> Md {
        // SAFETY: `b` is a live DIBuilder and `ops` a live slice whose length is passed as the
        // count.
        unsafe { di::LLVMDIBuilderCreateExpression(b, ops.as_mut_ptr(), ops.len()) }
    }

    pub(super) fn variable(
        b: LLVMDIBuilderRef,
        scope: Md,
        name: &str,
        arg: u32,
        file: Md,
        line: u32,
        ty: Md,
    ) -> Md {
        let (n, nl) = s(name);

        // SAFETY: `b`, `scope`, `file` and `ty` are live metadata of one builder; the name is a
        // (pointer, length) pair that LLVM copies.
        unsafe {
            if arg > 0 {
                di::LLVMDIBuilderCreateParameterVariable(b, scope, n, nl, arg, file, line, ty, 1, 0)
            } else {
                di::LLVMDIBuilderCreateAutoVariable(b, scope, n, nl, file, line, ty, 1, 0, 0)
            }
        }
    }

    pub(super) fn declare(
        b: LLVMDIBuilderRef,
        storage: PointerValue,
        var: Md,
        expr: Md,
        loc: Md,
        block: BasicBlock,
    ) {
        // SAFETY: `b`, `var`, `expr` and `loc` are live metadata of one builder, and `storage` and
        // `block` live values of the function being lowered.
        unsafe {
            di::LLVMDIBuilderInsertDeclareRecordAtEnd(
                b,
                storage.as_value_ref(),
                var,
                expr,
                loc,
                block.as_mut_ptr(),
            );
        }
    }

    pub(super) fn global_variable(b: LLVMDIBuilderRef, var: &GlobalVar) -> Md {
        let GlobalVar {
            place: Place {
                scope,
                file,
            },
            name,
            linkage,
            line,
            ty,
            local,
            expr,
        } = *var;
        let (n, nl) = s(name);
        let (l, ll) = s(linkage);

        // SAFETY: `b`, `scope`, `file`, `ty` and `expr` are live metadata of one builder; the name
        // and linkage name are (pointer, length) pairs that LLVM copies.
        unsafe {
            di::LLVMDIBuilderCreateGlobalVariableExpression(
                b,
                scope,
                n,
                nl,
                l,
                ll,
                file,
                line,
                ty,
                local as i32,
                expr,
                std::ptr::null_mut(),
                0,
            )
        }
    }

    pub(super) fn attach_global(global: GlobalValue, kind: u32, gve: Md) {
        // SAFETY: `global` is a live global of the module and `gve` its global-variable-expression
        // metadata.
        unsafe { inkwell::llvm_sys::core::LLVMGlobalSetMetadata(global.as_value_ref(), kind, gve) }
    }

    pub(super) fn create(module: &Module) -> LLVMDIBuilderRef {
        // SAFETY: `module` is a live module; the builder lives until `dispose`.
        unsafe { di::LLVMCreateDIBuilder(module.as_mut_ptr()) }
    }

    pub(super) fn finalize(b: LLVMDIBuilderRef) {
        // SAFETY: `b` is a live DIBuilder that has not been disposed.
        unsafe { di::LLVMDIBuilderFinalize(b) }
    }

    pub(super) fn dispose(b: LLVMDIBuilderRef) {
        // SAFETY: `b` is a live DIBuilder, and no metadata it made is used afterwards.
        unsafe { di::LLVMDisposeDIBuilder(b) }
    }
}

/// Module-wide debug info state: the `DIBuilder`, compile unit, files and types.
pub(crate) struct DebugInfo<'ctx, 'p> {
    ctx: &'ctx Context,
    builder: LLVMDIBuilderRef,
    program: &'p Program,
    optimized: bool,
    /// `DIFile` per source file id.
    files: RefCell<HashMap<u32, Md>>,
    /// Debug type per `Program::debug_types` key (`None`: no storage, e.g. `void`).
    types: RefCell<HashMap<u32, Option<Md>>>,
    subroutine_type: Md,
    cu_file: Md,
    format: DebugFormat,
}

impl Drop for DebugInfo<'_, '_> {
    fn drop(&mut self) {
        raw::dispose(self.builder);
    }
}

impl<'ctx, 'p> DebugInfo<'ctx, 'p> {
    pub(crate) fn new(
        ctx: &'ctx Context,
        module: &Module<'ctx>,
        program: &'p Program,
        format: DebugFormat,
        optimized: bool,
    ) -> Self {
        let i32t = ctx.i32_type();

        module.add_basic_value_flag(
            "Debug Info Version",
            FlagBehavior::Warning,
            i32t.const_int(inkwell::debug_info::debug_metadata_version() as u64, false),
        );

        match format {
            DebugFormat::Dwarf(version) => module.add_basic_value_flag(
                "Dwarf Version",
                FlagBehavior::Warning,
                i32t.const_int(version as u64, false),
            ),
            DebugFormat::CodeView => module.add_basic_value_flag(
                "CodeView",
                FlagBehavior::Warning,
                i32t.const_int(1, false),
            ),
        }

        let builder = raw::create(module);
        let mut this = DebugInfo {
            ctx,
            builder,
            program,
            optimized,
            files: RefCell::new(HashMap::default()),
            types: RefCell::new(HashMap::default()),
            subroutine_type: std::ptr::null_mut(),
            cu_file: std::ptr::null_mut(),
            format,
        };
        let main_file = program
            .funcs
            .iter()
            .flatten()
            .find(|f| f.name == "main")
            .map_or(0, |f| f.source_file);

        this.cu_file = this.unit_file(main_file);
        raw::compile_unit(builder, this.cu_file, optimized);
        this.subroutine_type = raw::subroutine_type(builder, this.cu_file);
        this
    }

    /// Resolve forward references; must run before the module is verified or emitted.
    pub(crate) fn finalize(&self) {
        raw::finalize(self.builder);
    }

    /// The path of source file `id` as an absolute path.
    fn absolute_path(&self, id: u32) -> PathBuf {
        let path = self
            .program
            .file_paths
            .get(id as usize)
            .map_or("<unknown>.jai", |p| p.as_str());
        std::path::absolute(path).unwrap_or_else(|_| Path::new(path).to_path_buf())
    }

    /// The file of the compile unit, named by its whole path. DWARF 5 puts it in line table entry
    /// 0, and LLVM folds every later file with the same name into that entry whatever its folder:
    /// the lines of each `module.jai` would read as the main file's. A name no other file has
    /// keeps them apart.
    fn unit_file(&self, id: u32) -> Md {
        let absolute = self.absolute_path(id);
        let dir = absolute
            .parent()
            .map_or_else(String::new, |d| d.to_string_lossy().into_owned());

        raw::file(self.builder, &absolute.to_string_lossy(), &dir)
    }

    fn file(&self, id: u32) -> Md {
        if let Some(&f) = self.files.borrow().get(&id) {
            return f;
        }

        let path = self
            .program
            .file_paths
            .get(id as usize)
            .map_or("<unknown>.jai", |p| p.as_str());
        let absolute = self.absolute_path(id);
        let name = absolute
            .file_name()
            .map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned());
        let dir = absolute
            .parent()
            .map_or_else(String::new, |d| d.to_string_lossy().into_owned());
        let f = raw::file(self.builder, &name, &dir);

        self.files.borrow_mut().insert(id, f);
        f
    }

    /// The debug type for a `Program::debug_types` key.
    fn ty(&self, key: u32) -> Option<Md> {
        if let Some(&t) = self.types.borrow().get(&key) {
            return t;
        }

        let b = self.builder;
        let Some(t) = self.program.debug_types.get(&key) else {
            self.types.borrow_mut().insert(key, None);
            return None;
        };
        let bits = t.size * 8;
        let align_bits = (t.align * 8) as u32;
        let layout = raw::Layout {
            bits,
            align_bits,
        };
        let scope = self.cu_file;
        // `CodeView` names are the ones natvis files can match (`codeview_names.rs`).
        let name = match self.format {
            DebugFormat::CodeView => std::borrow::Cow::Owned(codeview_name(&t.name)),
            DebugFormat::Dwarf(_) => std::borrow::Cow::Borrowed(t.name.as_str()),
        };
        let md = match &t.kind {
            DebugTypeKind::Void => None,
            DebugTypeKind::Bool => Some(raw::basic(b, &t.name, bits, DW_ATE_BOOLEAN)),
            DebugTypeKind::Int {
                signed,
            } => {
                let encoding = if *signed {
                    DW_ATE_SIGNED
                } else {
                    DW_ATE_UNSIGNED
                };
                Some(self.named_basic(&t.name, bits, encoding))
            }
            DebugTypeKind::Char => Some(raw::basic(b, &t.name, 8, DW_ATE_UNSIGNED_CHAR)),
            DebugTypeKind::Float => Some(self.named_basic(&t.name, bits, DW_ATE_FLOAT)),
            DebugTypeKind::Pointer(p) => {
                // A pointer breaks no cycle by itself; structs insert themselves first.
                let pointee = self.ty(*p).unwrap_or(std::ptr::null_mut());
                Some(raw::pointer(b, pointee, ""))
            }
            DebugTypeKind::Typedef(base) => {
                let base = self.ty(*base).unwrap_or(std::ptr::null_mut());
                Some(raw::typedef(b, base, &name, self.cu_file, scope))
            }
            DebugTypeKind::Array {
                elem,
                count,
            } => self
                .ty(*elem)
                .map(|e| raw::array(b, e, *count, bits, align_bits)),
            DebugTypeKind::Enum {
                base,
                members,
                flags,
            } => {
                let base_type = self.program.debug_types.get(base);
                let unsigned = matches!(
                    base_type.map(|t| &t.kind),
                    Some(DebugTypeKind::Int {
                        signed: false
                    })
                );
                let mut base_md = self.ty(*base).unwrap_or(std::ptr::null_mut());

                // An `enum_flags` names its base `enum_flags <base>`, which the debugger
                // visualizers read (docs/tools/debugger-visualizers.md).
                if *flags && !base_md.is_null() {
                    let base_name = base_type.map_or("", |t| t.name.as_str());
                    let flags_name = format!("enum_flags {base_name}");

                    base_md = raw::typedef(b, base_md, &flags_name, self.cu_file, scope);
                }

                let base = base_md;

                Some(raw::enumeration(
                    b,
                    raw::Place {
                        scope,
                        file: self.cu_file,
                    },
                    &name,
                    layout,
                    members,
                    base,
                    unsigned,
                ))
            }
            DebugTypeKind::Struct {
                fields,
                union,
            } => {
                let tag = if *union {
                    DW_TAG_UNION_TYPE
                } else {
                    DW_TAG_STRUCTURE_TYPE
                };
                // A nested struct lives in its owner's scope, so debuggers name it
                // `Owner::Name`. Describing the owner can reach this struct through the owner's
                // fields; then it is done.
                let scope = match t.scope.and_then(|owner| self.ty(owner)) {
                    Some(owner) => owner,
                    None => scope,
                };
                let done = self.types.borrow().get(&key).copied();

                if let Some(done) = done {
                    return done;
                }

                // Insert a forward declaration first so self-referential fields resolve.
                let temp = raw::forward_struct(
                    b,
                    tag,
                    raw::Place {
                        scope,
                        file: self.cu_file,
                    },
                    &name,
                    layout,
                );

                self.types.borrow_mut().insert(key, Some(temp));
                let mut members = Vec::with_capacity(fields.len());

                for f in fields {
                    let Some(fty) = self.ty(f.ty) else {
                        continue;
                    };
                    let (size, align) = self
                        .program
                        .debug_types
                        .get(&f.ty)
                        .map_or((0, 1), |t| (t.size, t.align));
                    let field_layout = raw::Layout {
                        bits: size * 8,
                        align_bits: (align * 8) as u32,
                    };

                    members.push(raw::member(
                        b,
                        raw::Place {
                            scope: temp,
                            file: self.cu_file,
                        },
                        &f.name,
                        field_layout,
                        f.offset * 8,
                        fty,
                    ));
                }

                let real = raw::composite(
                    b,
                    *union,
                    raw::Place {
                        scope,
                        file: self.cu_file,
                    },
                    &name,
                    layout,
                    &mut members,
                );

                raw::replace(temp, real);
                Some(real)
            }
        };

        self.types.borrow_mut().insert(key, md);
        md
    }

    /// A basic type that debuggers show by its Jai name. LLDB maps DWARF base types to C
    /// types by encoding and size (`s64` would print as `long`), but keeps typedef names.
    fn named_basic(&self, name: &str, bits: u64, encoding: u32) -> Md {
        let base = raw::basic(self.builder, name, bits, encoding);
        raw::typedef(self.builder, base, name, self.cu_file, self.cu_file)
    }

    /// Describe a program global (call where the global is defined).
    pub(crate) fn global(
        &self,
        gv: GlobalValue<'ctx>,
        linkage_name: &str,
        local: bool,
        g: &DebugGlobal,
    ) {
        let Some(ty) = self.ty(g.ty) else {
            return;
        };
        let file = self.file(g.file);
        let expr = raw::expression(self.builder, &mut []);
        let gve = raw::global_variable(
            self.builder,
            &raw::GlobalVar {
                place: raw::Place {
                    scope: file,
                    file,
                },
                name: &g.name,
                linkage: linkage_name,
                line: g.line,
                ty,
                local,
                expr,
            },
        );

        raw::attach_global(gv, self.ctx.get_kind_id("dbg"), gve);
    }

    /// Attach a subprogram to `function` and position both builders' debug locations at
    /// its first line.
    pub(crate) fn begin_function(
        &self,
        func: &Func,
        function: FunctionValue<'ctx>,
        local: bool,
        builder: &Builder<'ctx>,
        allocas: &Builder<'ctx>,
    ) -> FnDebug<'ctx> {
        let debug = func.debug.as_deref();
        let file = self.file(func.source_file);
        let line = debug.map_or_else(|| first_line(func).unwrap_or(0), |d| d.line);
        let name = debug.map_or(func.name.as_str(), |d| d.name.as_str());
        let name = if name.is_empty() {
            func.name.as_str()
        } else {
            name
        };
        // No linkage name: debuggers would show the internal symbol (`name.index`) instead.
        let sp = raw::function(
            self.builder,
            &raw::FunctionDesc {
                file,
                name,
                linkage: "",
                line,
                ty: self.subroutine_type,
                local,
                optimized: self.optimized,
            },
        );

        raw::set_subprogram(function, sp);
        // The entry block (allocas, parameter binding; `declare_vars` also stores scalar
        // parameters to their slots there) is where LLVM puts the end of the prologue, so it
        // gets the first statement's line: a breakpoint on the procedure stops there with
        // the parameters in place. Code before the first statement in the body (parameter
        // spills, stack trace bookkeeping) is line 0, which stepping skips.
        // Allocas have no location: -O0 instruction selection materializes their addresses
        // where they are used and would attribute that code to the entry line.
        let first = first_line(func).unwrap_or(line);
        let entry = raw::location(self.ctx, first, 0, sp);

        raw::set_location(builder, entry);
        raw::set_location(allocas, std::ptr::null_mut());
        let scope_count = debug.map_or(1, |d| d.scopes.len().max(1));
        let mut scopes = vec![None; scope_count];

        scopes[0] = Some(sp);
        FnDebug {
            file,
            entry,
            start: (0, 0, 0),
            current: (0, 0, 0),
            scopes,
            block_entry: vec![None; func.blocks.len()],
            watch: Vec::new(),
            _marker: std::marker::PhantomData,
        }
    }
}

/// Line of the first statement of a function (blocks are not in source order, and the
/// stack trace instrumentation moves the entry block's code to the end).
fn first_line(func: &Func) -> Option<u32> {
    func.blocks
        .iter()
        .flat_map(|b| &b.insts)
        .filter_map(|i| match i {
            Inst::Loc {
                line, ..
            } if *line > 0 => Some(*line),
            _ => None,
        })
        .min()
}

/// Per-function debug state while its body is lowered.
pub(crate) struct FnDebug<'ctx> {
    file: Md,
    /// Location of the entry block's branch into the body (the end of the prologue).
    entry: Md,
    /// (line, col, scope) at the function's start (line 0: before the first statement).
    start: (u32, u32, u32),
    current: (u32, u32, u32),
    /// `DIScope` per `FuncDebug::scopes` entry, created on first use.
    scopes: Vec<Option<Md>>,
    /// The location in effect where each IR block starts (from its first lowered predecessor).
    block_entry: Vec<Option<(u32, u32, u32)>>,
    /// Variables whose address is an instruction result: the slot it is copied to.
    pub watch: Vec<(Val, PointerValue<'ctx>)>,
    _marker: std::marker::PhantomData<&'ctx ()>,
}

impl<'ctx> FnDebug<'ctx> {
    fn scope(&mut self, di: &DebugInfo<'ctx, '_>, func: &Func, index: u32) -> Md {
        let index = index as usize;

        if let Some(Some(s)) = self.scopes.get(index) {
            return *s;
        }

        let Some(info) = func
            .debug
            .as_ref()
            .and_then(|d| d.scopes.get(index).copied())
        else {
            return self.scopes[0].expect("subprogram");
        };
        let parent = if info.parent as usize == index {
            self.scopes[0].expect("subprogram")
        } else {
            self.scope(di, func, info.parent)
        };
        let block = raw::lexical_block(di.builder, parent, self.file, info.line, info.col);

        self.scopes[index] = Some(block);
        block
    }

    fn apply(&mut self, di: &DebugInfo<'ctx, '_>, func: &Func, builder: &Builder<'ctx>) {
        let (line, col, scope) = self.current;
        let scope = self.scope(di, func, scope);

        raw::set_location(builder, raw::location(di.ctx, line, col, scope));
    }

    /// An `Inst::Loc` marker.
    pub(crate) fn loc(
        &mut self,
        di: &DebugInfo<'ctx, '_>,
        func: &Func,
        builder: &Builder<'ctx>,
        line: u32,
        col: u32,
        scope: u32,
    ) {
        if self.current != (line, col, scope) {
            self.current = (line, col, scope);
            self.apply(di, func, builder);
        }
    }

    /// Before lowering IR block `b`: continue from the location its predecessor ended at.
    pub(crate) fn enter_block(
        &mut self,
        di: &DebugInfo<'ctx, '_>,
        func: &Func,
        builder: &Builder<'ctx>,
        b: usize,
    ) {
        self.current = self.block_entry[b].unwrap_or(self.start);
        self.apply(di, func, builder);
    }

    /// After lowering a block: its successors start where it ended.
    pub(crate) fn leave_block(&mut self, term: &Term) {
        let mut mark = |b: jaic::ir::BlockId| {
            let entry = &mut self.block_entry[b.0 as usize];

            if entry.is_none() {
                *entry = Some(self.current);
            }
        };

        match term {
            Term::Jump(b) => mark(*b),
            Term::Branch {
                then_block,
                else_block,
                ..
            } => {
                mark(*then_block);
                mark(*else_block);
            }
            Term::Switch {
                cases,
                default,
                ..
            } => {
                for (_, b) in cases {
                    mark(*b);
                }

                mark(*default);
            }
            Term::Ret(_) | Term::Unreachable => {}
        }
    }

    /// Describe the function's variables. `slots` are the slot allocas, `vals` the values
    /// bound so far (the parameters); variables at other addresses are copied to a pointer
    /// slot when their address is computed (`watch`).
    pub(crate) fn declare_vars(
        &mut self,
        di: &DebugInfo<'ctx, '_>,
        func: &Func,
        slots: &[PointerValue<'ctx>],
        vals: &[Option<BasicValueEnum<'ctx>>],
        allocas: &Builder<'ctx>,
        alloca_block: BasicBlock<'ctx>,
    ) {
        let Some(debug) = func.debug.as_deref() else {
            return;
        };

        if debug.vars.is_empty() {
            return;
        }

        let mut slot_of: HashMap<u32, u32> = HashMap::default();

        for inst in func.blocks.iter().flat_map(|b| &b.insts) {
            if let Inst::SlotAddr {
                dst,
                slot,
            } = inst
            {
                slot_of.insert(dst.0, slot.0);
            }
        }

        // (slot, value) pairs the body stores as a scalar. An aggregate parameter arrives as
        // a pointer that the body copies from; storing that pointer into the parameter's slot
        // would write the address, not the value, and past the end of a slot under 8 bytes.
        let mut scalar_stores = jaic::fxhash::HashSet::default();

        for inst in func.blocks.iter().flat_map(|b| &b.insts) {
            if let Inst::Store {
                addr,
                value,
                ..
            } = inst
                && let Some(&slot) = slot_of.get(&addr.0)
            {
                scalar_stores.insert((slot, value.0));
            }
        }

        // The stores below have no location: they belong to the prologue, so LLVM ends the
        // prologue after them, where a breakpoint on the procedure sees the parameters.
        let deref = raw::expression(di.builder, &mut [DW_OP_DEREF]);
        let direct = raw::expression(di.builder, &mut []);
        let ptr_ty = di.ctx.ptr_type(inkwell::AddressSpace::default());
        let mut seen = jaic::fxhash::HashSet::default();

        for var in &debug.vars {
            if !seen.insert((var.name.as_str(), var.scope, var.line, var.col, var.arg)) {
                continue;
            }

            let Some(ty) = di.ty(var.ty) else {
                continue;
            };
            let scope = self.scope(di, func, var.scope);
            let (storage, expr) = if let Some(&slot_id) = slot_of.get(&var.addr.0) {
                let slot = slots[slot_id as usize];

                // A scalar parameter spilled to its slot: store it already in the entry
                // block, where a breakpoint on the procedure stops (the body stores it again).
                if var.arg > 0
                    && scalar_stores.contains(&(slot_id, var.arg - 1))
                    && let Some(value) = vals.get(var.arg as usize - 1).copied().flatten()
                {
                    let _ = allocas.build_store(slot, value);
                }

                (slot, direct)
            } else {
                let Ok(spill) = allocas.build_alloca(ptr_ty, "dbg.addr") else {
                    continue;
                };

                match vals.get(var.addr.0 as usize).copied().flatten() {
                    Some(value) => {
                        if allocas.build_store(spill, value).is_err() {
                            continue;
                        }
                    }
                    None => self.watch.push((var.addr, spill)),
                }

                (spill, deref)
            };
            let dvar = raw::variable(
                di.builder, scope, &var.name, var.arg, self.file, var.line, ty,
            );
            let loc = raw::location(di.ctx, var.line, var.col, scope);

            raw::declare(di.builder, storage, dvar, expr, loc, alloca_block);
        }
    }

    /// Before the entry block's branch into the body is built.
    pub(crate) fn finish_entry(&self, allocas: &Builder<'ctx>) {
        raw::set_location(allocas, self.entry);
    }

    /// The pointer slot a watched variable address is copied to.
    pub(crate) fn watched(&self, v: Val) -> Option<PointerValue<'ctx>> {
        self.watch.iter().find(|(w, _)| *w == v).map(|&(_, p)| p)
    }
}
