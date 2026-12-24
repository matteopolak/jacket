//! Native debug information (DWARF and `CodeView`) for lowered programs.
//!
//! 1. **Sema records** (`sema/debug_info.rs`), only when `Options::debug_info` is set (never for `-interp`/`-check`):
//!    - `begin_func_debug` gives each procedure an `ir::FuncDebug` table: name, line, result type, lexical scopes, variables.
//!    - `debug_var` records a named local, parameter, result or loop variable with its type, line and the IR value holding its address. Temporaries and `_` are skipped.
//!    - Every `Inst::Loc` carries a scope index so the backend picks the right lexical block. A macro expansion's block nests in the block of its call site, so a breakpoint in the body shows the caller's locals as well as the body's own.
//!    - `collect_debug_types` turns each referenced type into an `ir::DebugType`. `string` is `{count, data}`, arrays are `{count, data, allocated, allocator}`, `Type` is a typedef of `*Type_Info`, and `Code` and procedure types are typedefs of `*void`. An `enum_flags`'s underlying type is a typedef named `enum_flags <base>`, `CodeView` names are natvis-compatible templates (`jai::Array_View<s64>`), and a struct declared in another's body (`StructInfo::owner`) is nested in its owner (`DebugType::scope`), so debuggers name it `Table(...)::Entry`.
//!
//! 2. **LLVM backend** (`jaic-llvm/src/debuginfo.rs`, hooks in `lower.rs`):
//!    - One `DIBuilder` and compile unit per module; each split codegen unit has its own. Each function gets a `DISubprogram`.
//!    - Code before the first statement (parameter spills, stack-trace bookkeeping) is line 0, which debuggers skip. The entry branch carries the first statement's line, so `b proc` stops with parameters readable.
//!    - A variable at a `SlotAddr` gets a `#dbg_declare` on that alloca. Aggregate parameters arrive by pointer, so the pointer is stored in a `dbg.addr` slot with `DW_OP_deref`.
//!    - A lexical block is made only for a scope that declares a variable; locations in any other scope use the nearest enclosing one that does, so the variables visible at each location are the same and the compiler builds fewer scopes (`stand_in_scopes`).
//!    - Scalars are typedefs over DWARF base types, because LLDB names base types after the C type of the same size (`s64` would print as `long`).
//!
//! 3. **Cranelift backend** (`jaic-cranelift/src/debuginfo.rs`) writes the same description: DWARF with `gimli` through `jaic-dwarf` (shared with `direct`), and on Windows `CodeView` (`codeview.rs`) with the natvis-compatible names of `jaic-native/src/codeview_names.rs`; lines come from Cranelift's source-location ranges, variables are at frame-pointer offsets.
//!
//! 4. **CLI, macOS.** The linker leaves DWARF in the object files. An optimised build (`-O1`+) runs `dsymutil` into `output.dSYM`. An `-O0` build skips that and keeps its objects in `.build/` beside the output (or in `-intermediate_path` when it is given), which lldb reads through the debug map; add `.build/` to `.gitignore`. A sanitized build writes the `.dSYM` at `-O0` too. A build that will run `dsymutil` looks for it before compiling and stops with an error if it is missing. Setting `JAIC_DSYM` writes the `.dSYM` and deletes the objects at any level. On Linux the linker copies `.debug_*` into the executable.
//!
//! Changing it:
//!
//! - New named variable: `self.debug_var(f, scope, name, span, (ty, addr), 0)` where the entity is added. The address must stay valid for its scope.
//! - New type kind: `describe_debug_type` (sema) and `DebugInfo::ty` (backend).
//! - Lines come only from statements in the procedure's own file; macro or `#insert` code from other files keeps the caller's line.
//! - Windows: `DebugFormat::for_target` selects `CodeView`, and `link` passes `/DEBUG /PDB:<stem>.pdb`.
//! - Gotchas: every call to a function with debug info inside a function with a `DISubprogram` needs a location, so never build calls while the builder has none. Allocas get no location. Use the helpers in `crates/jaic-llvm/src/llvm_c/debuginfo.rs` (the only place that calls the `DIBuilder`), not inkwell's `insert_declare_*`. On ELF, tail-merged `.debug_str` makes `llvm-dwarfdump --verify` complain; the tests tolerate exactly that.
//!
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
//! LLVM-C `DIBuilder` API directly, through `crate::llvm_c::debuginfo`.
//! See `docs/targets/debug-info.md`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use inkwell::basic_block::BasicBlock;
use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::llvm_sys::prelude::{LLVMDIBuilderRef, LLVMMetadataRef};
use inkwell::module::{FlagBehavior, Module};
use inkwell::values::{BasicValueEnum, FunctionValue, GlobalValue, PointerValue};
use jaic::fxhash::HashMap;
use jaic::ir::{DebugGlobal, DebugTypeKind, Func, Inst, Program, Term, Val};
use jaic_native::codeview_names::codeview_name;

use crate::llvm_c::debuginfo as raw;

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
                // visualizers read (docs/targets/debugger-visualizers.md).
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
                ..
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
    pub(crate) fn global(&self, gv: GlobalValue<'ctx>, local: bool, g: &DebugGlobal) {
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
                // No linkage name, as for procedures: gdb knows a variable by it when there is one.
                linkage: "",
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
        // A `.pdb` keeps only this name, so a polymorphic instance (`name#key`) carries its key in it.
        let name = match func.name.strip_prefix(name) {
            Some(rest) if rest.starts_with('#') && matches!(self.format, DebugFormat::CodeView) => {
                func.name.as_str()
            }
            _ => name,
        };
        let result = debug
            .and_then(|d| d.result)
            .and_then(|key| self.ty(key))
            .unwrap_or(std::ptr::null_mut());
        let ty = raw::subroutine_type(self.builder, self.cu_file, result);
        // No linkage name: debuggers would show the internal symbol (`name.index`) instead.
        let sp = raw::function(
            self.builder,
            &raw::FunctionDesc {
                file,
                name,
                linkage: "",
                line,
                ty,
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
            stand_in: debug.map_or_else(Vec::new, stand_in_scopes),
            scopes,
            block_entry: vec![None; func.blocks.len()],
            watch: Vec::new(),
            _marker: std::marker::PhantomData,
        }
    }
}

/// Whether `func` is the shim the compiler makes around `main`. It has no source, so a
/// description of it would leave a debugger to put its code at whatever line comes before it.
pub(crate) fn is_entry_shim(func: &Func) -> bool {
    func.debug.is_none() && func.name == "__entry_point"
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

/// For each scope of `debug`, the scope whose lexical block stands for it. A block that declares
/// no variable shows a debugger what the block around it shows, so every location in it uses the
/// nearest enclosing scope that declares one (0, the procedure itself, at the outermost).
fn stand_in_scopes(debug: &jaic::ir::FuncDebug) -> Vec<u32> {
    let count = debug.scopes.len();
    let mut declares = vec![false; count];

    for var in &debug.vars {
        if let Some(d) = declares.get_mut(var.scope as usize) {
            *d = true;
        }
    }

    (0..count)
        .map(|start| {
            let mut at = start;

            for _ in 0..=count {
                let parent = debug.scopes[at].parent as usize;

                if at == 0 || declares[at] {
                    return at as u32;
                }

                if parent == at || parent >= count {
                    return 0;
                }

                at = parent;
            }

            0
        })
        .collect()
}

/// Per-function debug state while its body is lowered.
pub(crate) struct FnDebug<'ctx> {
    file: Md,
    /// Location of the entry block's branch into the body (the end of the prologue).
    entry: Md,
    /// (line, col, scope) at the function's start (line 0: before the first statement).
    start: (u32, u32, u32),
    current: (u32, u32, u32),
    /// The scope whose block describes each `FuncDebug::scopes` entry: itself when it declares a
    /// variable, else the nearest enclosing one that does (`stand_in_scopes`).
    stand_in: Vec<u32>,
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
        let index = self.stand_in.get(index as usize).map_or(index, |&s| s) as usize;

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

                (
                    slot,
                    if var.indirect {
                        deref
                    } else {
                        direct
                    },
                )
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
