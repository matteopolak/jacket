//! Declaring functions, foreign symbols and globals, and initializing globals.
use inkwell::DLLStorageClass;
use inkwell::GlobalVisibility;
use inkwell::attributes::{Attribute, AttributeLoc};
use inkwell::module::Linkage;
use inkwell::types::BasicTypeEnum;
use inkwell::values::{BasicValueEnum, FunctionValue, GlobalValue, PointerValue};
use jaic::ir::{Foreign, Func, Global, Linkage as IrLinkage, RelocTarget};

use super::error::Error;
use super::{Backend, R};

impl<'ctx, 'p> Backend<'ctx, 'p> {
    pub(super) fn owns_func(&self, i: usize) -> bool {
        self.shard.is_none_or(|s| s.plan.func_owner[i] == s.index)
    }

    pub(super) fn owns_global(&self, i: usize) -> bool {
        self.shard.is_none_or(|s| s.plan.global_owner[i] == s.index)
    }

    /// Whether a `#program_export` is one of `Wasi_Runtime`'s C library definitions (`malloc`,
    /// `fopen`, `fma`...) rather than an entry point. Those stay external symbols, which the
    /// program's references bind to, but are not exports of the wasm module: wasm-ld then drops
    /// the ones nothing calls, as it would members of a C library. `_start` is still exported.
    fn is_wasi_library(&self, func: &jaic::ir::Func, name: &str) -> bool {
        name != "_start"
            && self
                .program
                .file_paths
                .get(func.source_file as usize)
                .and_then(|p| std::path::Path::new(p).parent()?.file_name())
                .is_some_and(|dir| dir == "wasi-runtime")
    }

    /// Whether other modules refer to internal function `i`, or this one only declares it.
    fn func_across(&self, i: usize) -> bool {
        self.shard
            .is_some_and(|s| s.plan.func_shared[i] || !self.owns_func(i))
    }

    /// [`Self::func_across`] for a global.
    fn global_across(&self, i: usize) -> bool {
        self.shard
            .is_some_and(|s| s.plan.global_shared[i] || !self.owns_global(i))
    }

    /// Linkage of an internal symbol: hidden and external when it is used `across` modules,
    /// internal when this module alone uses it.
    fn internal_linkage(&self, gv: GlobalValue<'ctx>, across: bool) {
        if across {
            gv.set_linkage(Linkage::External);

            // COFF has no hidden visibility, and MinGW would list the symbol in an unquoted
            // `-exclude-symbols:` linker directive, which names with spaces break.
            if !self.arch.is_windows() {
                gv.set_visibility(GlobalVisibility::Hidden);
            }
        } else {
            gv.set_linkage(Linkage::Internal);
        }
    }

    /// Declare the program's function or foreign of this name, if it has one, before code that
    /// looks a symbol up by name adds its own: the module would otherwise rename the later one.
    pub(super) fn declare_named(&self, name: &str) {
        if let Some(&i) = self.exports.get(name) {
            self.func(i);
        }

        if let Some(&id) = self.foreign_ids.get(name) {
            self.foreign(id);
        }
    }

    /// The declaration of program function `i`, made on first use (`None`: never lowered).
    pub(super) fn func(&self, i: usize) -> Option<FunctionValue<'ctx>> {
        let func = self.program.funcs.get(i)?.as_ref()?;
        Some(*self.funcs[i].get_or_init(|| self.declare_function(i, func)))
    }

    fn declare_function(&self, i: usize, func: &Func) -> FunctionValue<'ctx> {
        let lowered = self.lower_sig(&func.sig);
        let name = match &func.linkage {
            IrLinkage::Export(name) => name.clone(),
            IrLinkage::Internal if self.func_across(i) => {
                self.program.func_symbol(i) + &self.suffix
            }
            IrLinkage::Internal => self.program.func_symbol(i),
        };
        let f = self
            .module
            .add_function(&name, lowered.fn_ty, Some(Linkage::External));

        if func.linkage == IrLinkage::Internal {
            self.internal_linkage(f.as_global_value(), self.func_across(i));
        } else if self.arch.is_windows()
            && self.owns_func(i)
            && !self.target.exports_through_linker(&name)
        {
            // `#program_export`: in a DLL's export table (harmless in an executable). A name
            // the object's directives cannot carry goes to the linker instead (`LinkRequest::exports`).
            f.as_global_value()
                .set_dll_storage_class(DLLStorageClass::Export);
        } else if self.arch.is_wasm() && self.owns_func(i) && !self.is_wasi_library(func, &name) {
            // `#program_export`: an export of the wasm module, which is how the host calls in.
            f.add_attribute(
                AttributeLoc::Function,
                self.ctx.create_string_attribute("wasm-export-name", &name),
            );
        }

        if self.imported.get(i).copied().unwrap_or(false) {
            f.as_global_value()
                .set_linkage(Linkage::AvailableExternally);
        }

        self.apply_attrs(&lowered, |loc, attr| f.add_attribute(loc, attr));
        // The frontend already uses these guarantees to omit null checks. Map IR
        // parameters through the ABI plan: C aggregates may expand or disappear.
        let mut index = 0;

        for (param, plan) in lowered.params.iter().enumerate() {
            use super::plan::ParamPlan;

            if lowered.is_sret(index as usize) {
                index += 1;
            }

            match plan {
                ParamPlan::Scalar(jaic::ir::Ty::Ptr)
                    if func.trusted.contains(&jaic::ir::Val(param as u32)) =>
                {
                    f.add_attribute(
                        AttributeLoc::Param(index),
                        self.ctx
                            .create_enum_attribute(Attribute::get_named_enum_kind_id("nonnull"), 0),
                    );
                }
                _ => {}
            }

            index += match plan {
                ParamPlan::Dropped => 0,
                ParamPlan::Agg(_, jaic::abi::Passing::Registers(pieces)) => pieces.len() as u32,
                _ => 1,
            };
        }

        let inline = match func.inline {
            jaic::ir::InlineHint::Always => Some("alwaysinline"),
            jaic::ir::InlineHint::Never => Some("noinline"),
            jaic::ir::InlineHint::Default if self.no_inline.get(i).copied().unwrap_or(false) => {
                Some("noinline")
            }
            jaic::ir::InlineHint::Default => None,
        };

        if let Some(name) = inline {
            f.add_attribute(
                AttributeLoc::Function,
                self.ctx
                    .create_enum_attribute(Attribute::get_named_enum_kind_id(name), 0),
            );
        }

        if let Some(section) = &func.section {
            crate::llvm_c::set_section_name(f, section);
        }

        if func.cold
            || self
                .program
                .check_failed
                .is_some_and(|id| id.0 as usize == i)
        {
            f.add_attribute(
                AttributeLoc::Function,
                self.ctx
                    .create_enum_attribute(Attribute::get_named_enum_kind_id("cold"), 0),
            );
        }

        if let Some(extra) = &func.target_features
            && let Some(all) = crate::simd::function_features(self.arch, &self.features, extra)
        {
            f.add_attribute(
                AttributeLoc::Function,
                self.ctx.create_string_attribute("target-features", &all),
            );
        }

        // Keep a frame record in every function that calls another, as clang does by default
        // on Apple and AArch64 targets. Without one, frame-pointer stack walks (macOS libc
        // `backtrace`, which Debug uses, and sampling profilers) stop at the first jaic frame.
        f.add_attribute(
            AttributeLoc::Function,
            self.ctx
                .create_string_attribute("frame-pointer", "non-leaf"),
        );

        if self.arch.is_wasm() {
            // Freestanding, like `-fno-builtin`: on wasm the C library is Jai code in the
            // same module (Wasi_Runtime), so a loop LLVM turned into a `strlen` or `memcmp`
            // call could end up calling itself.
            f.add_attribute(
                AttributeLoc::Function,
                self.ctx.create_string_attribute("no-builtins", ""),
            );
        }

        f
    }

    /// The address of foreign function or variable `id`, declared on first use.
    pub(super) fn foreign(&self, id: usize) -> PointerValue<'ctx> {
        *self.foreigns[id].get_or_init(|| self.declare_foreign(&self.program.foreigns[id]))
    }

    fn declare_foreign(&self, foreign: &'p Foreign) -> PointerValue<'ctx> {
        let Foreign {
            symbol,
            sig,
            is_data,
            ..
        } = foreign;

        if let Some(&p) = self.foreign_symbols.borrow().get(symbol.as_str()) {
            return p;
        }

        // A `#program_export` of the same name (a runtime written in Jai that supplies
        // `malloc`, say) is what the linker would bind the reference to. Use it directly:
        // a second LLVM function of that name would be renamed and stay undefined.
        let defined = if *is_data {
            None
        } else {
            self.exports
                .get(symbol.as_str())
                .and_then(|&i| self.func(i))
        };
        let ptr = if let Some(f) = defined {
            self.code_addr(f)
        } else if *is_data {
            let g = self.module.add_global(self.ctx.i8_type(), None, symbol);

            g.set_linkage(Linkage::External);
            // A Windows DLL exports a variable only as `__imp_<name>`, a pointer to it: import
            // libraries define no `<name>` for data. The toolchain says which libraries are DLLs.
            let dll = foreign
                .library
                .and_then(|l| self.program.libraries.get(l))
                .is_some_and(|l| self.target.toolchain().imports_data(&l.name, l.system));

            if dll {
                g.set_dll_storage_class(DLLStorageClass::Import);
            }

            g.as_pointer_value()
        } else {
            let lowered = self.lower_sig(sig);
            // A runtime may export a function under another name (see `Toolchain::renames`).
            let name = self.target.toolchain().rename(symbol);
            let f = match name.and_then(|name| self.module.get_function(name)) {
                Some(f) => f,
                None => self.module.add_function(
                    name.unwrap_or(symbol),
                    lowered.fn_ty,
                    Some(Linkage::External),
                ),
            };

            if self.arch.is_wasm() && !symbol.starts_with("llvm.") {
                self.wasm_import(f, symbol, foreign.library);
            }

            self.code_addr(f)
        };

        self.foreign_symbols
            .borrow_mut()
            .insert(symbol.as_str(), ptr);
        ptr
    }

    /// Make an undefined function a wasm import. The module is the `#library` it was declared
    /// with (`wasi_snapshot_preview1`), or `env` for the C library and for `#foreign` without
    /// one, which is where wasm-ld and most hosts look by default.
    pub(super) fn wasm_import(&self, f: FunctionValue<'ctx>, symbol: &str, library: Option<usize>) {
        let module = library
            .and_then(|i| self.program.libraries.get(i))
            .and_then(|lib| self.target.toolchain().import_module(&lib.name))
            .unwrap_or("env");

        for (key, value) in [("wasm-import-module", module), ("wasm-import-name", symbol)] {
            f.add_attribute(
                AttributeLoc::Function,
                self.ctx.create_string_attribute(key, value),
            );
        }
    }

    /// Initial-value layout of a global: runs of plain bytes interleaved with
    /// pointer relocations.
    fn segments(&self, g: &Global) -> Vec<Segment> {
        let slot = u64::from(self.layout.pointer_size);
        let size = g.size.max(g.init.len() as u64);
        let mut relocs: Vec<usize> = (0..g.relocs.len()).collect();

        relocs.sort_by_key(|&i| g.relocs[i].offset);
        let mut segs = Vec::new();
        let mut pos = 0u64;

        for i in relocs {
            let off = g.relocs[i].offset;

            if off < pos || off + slot > size {
                continue;
            }

            if off > pos {
                segs.push(Segment::Bytes(pos, off));
            }

            segs.push(Segment::Reloc(i));
            pos = off + slot;
        }

        if size > pos || segs.is_empty() {
            segs.push(Segment::Bytes(pos, size.max(1)));
        }

        segs
    }

    /// The program global `i`, declared on first use.
    pub(super) fn global(&self, i: usize) -> GlobalValue<'ctx> {
        *self.globals[i].get_or_init(|| {
            let g = &self.program.globals[i];
            let fields: Vec<BasicTypeEnum> = self
                .segments(g)
                .iter()
                .map(|s| match s {
                    Segment::Bytes(a, b) => self.bytes_ty(b - a),
                    Segment::Reloc(_) => self.ptr_ty().into(),
                })
                .collect();
            let ty = self.ctx.struct_type(&fields, true);
            let replicated = g.section.is_none() && self.replicated(g);
            // In a named section it is visible to the linker in a build of one module too.
            let visible = g.section.is_some() || !replicated && self.global_across(i);
            let name = match &g.export {
                Some(name) => name.clone(),
                None if visible => self.program.global_symbol(i) + &self.suffix,
                None => self.program.global_symbol(i),
            };
            let gv = self.module.add_global(ty, None, &name);

            gv.set_linkage(Linkage::External);

            // A variable in a named section is the linker script's to place or drop: it stays
            // visible and in one copy.
            if let Some(section) = &g.section {
                crate::llvm_c::set_section_name(gv, section);
            } else if replicated {
                gv.set_linkage(Linkage::Internal);
            } else if g.export.is_none() {
                self.internal_linkage(gv, visible);
            }

            // `#program_export`: in a DLL's export table, as a procedure is.
            if let Some(name) = &g.export
                && self.arch.is_windows()
                && self.owns_global(i)
                && !self.target.exports_through_linker(name)
            {
                gv.set_dll_storage_class(DLLStorageClass::Export);
            }

            if self.imported_globals.get(i).copied().unwrap_or(false) {
                gv.set_linkage(Linkage::AvailableExternally);
            }

            // A narrow target's ABI aligns 64-bit integers to 4, but a 64-bit atomic needs 8: a
            // variable of 8 bytes or more takes the preferred alignment, as a stack slot does.
            let align = if self.layout.is_narrow() && g.size >= 8 {
                g.align.max(8)
            } else {
                g.align
            };

            gv.set_alignment(align.max(1) as u32);
            gv.set_constant(g.read_only);
            gv
        })
    }

    pub(super) fn init_globals(&self) -> R<()> {
        for i in self.program.output_globals() {
            let g = &self.program.globals[i];

            if self.replicated(g) || !self.owns_global(i) && !self.imported_globals[i] {
                continue;
            }

            self.global(i).set_initializer(&self.initializer(g)?);
        }

        Ok(())
    }

    /// Whether every module that refers to the global gets a private copy of it
    /// (`partition::replicated`).
    fn replicated(&self, g: &Global) -> bool {
        self.shard.is_some() && crate::partition::replicated(g)
    }

    /// Give the private copies this module declared their contents.
    pub(super) fn init_replicated(&self) -> R<()> {
        for (i, g) in self.program.globals.iter().enumerate() {
            if self.replicated(g) && self.globals[i].get().is_some() {
                self.global(i).set_initializer(&self.initializer(g)?);
            }
        }

        Ok(())
    }

    fn initializer(&self, g: &Global) -> R<inkwell::values::StructValue<'ctx>> {
        let mut fields: Vec<BasicValueEnum> = Vec::new();

        for seg in self.segments(g) {
            match seg {
                Segment::Bytes(a, b) => {
                    // `init` may be shorter than the global: the rest is zero. Bytes go in as
                    // one ConstantDataArray (or an all-zero aggregate) instead of one
                    // ConstantInt per byte.
                    let end = (b as usize).min(g.init.len());
                    let start = (a as usize).min(end);
                    let data = &g.init[start..end];
                    let ty = crate::llvm_c::array_type(self.ctx.i8_type(), b - a);

                    if data.iter().all(|&x| x == 0) {
                        fields.push(ty.const_zero().into());
                    } else if data.len() as u64 == b - a {
                        fields.push(self.ctx.const_string(data, false).into());
                    } else {
                        let mut padded = data.to_vec();

                        padded.resize((b - a) as usize, 0);
                        fields.push(self.ctx.const_string(&padded, false).into());
                    }
                }
                Segment::Reloc(r) => {
                    let reloc = &g.relocs[r];
                    let base = match reloc.target {
                        RelocTarget::Global(id) => self.global(id.0 as usize).as_pointer_value(),
                        RelocTarget::Func(id) => self.func_ptr(id)?,
                        RelocTarget::Foreign(id) => self.foreign(id.0 as usize),
                    };
                    let ptr = if reloc.addend == 0 {
                        base
                    } else {
                        let offset = self.word_ty().const_int(reloc.addend as u64, true);

                        // A byte offset from the target, not `inttoptr (add (ptrtoint ..))`:
                        // which LLVM writes as the same relocation. Not `inbounds`: the address
                        // may be past the target.
                        #[allow(unsafe_code)]
                        // SAFETY: a constant expression; nothing is dereferenced.
                        unsafe {
                            base.const_gep(self.ctx.i8_type(), &[offset])
                        }
                    };

                    fields.push(ptr.into());
                }
            }
        }

        Ok(self.ctx.const_struct(&fields, true))
    }

    pub(super) fn func_ptr(&self, id: jaic::ir::FuncId) -> R<PointerValue<'ctx>> {
        match self.func(id.0 as usize) {
            Some(f) => Ok(self.code_addr(f)),
            None => Err(Error(format!(
                "function '{}' is referenced but was never lowered",
                self.program
                    .func_names
                    .get(id.0 as usize)
                    .map_or("?", |s| s)
            ))),
        }
    }
}

enum Segment {
    /// Plain initial bytes `[start, end)`.
    Bytes(u64, u64),
    /// Index into `Global::relocs`.
    Reloc(usize),
}
