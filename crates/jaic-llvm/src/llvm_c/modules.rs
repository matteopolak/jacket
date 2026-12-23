//! Module-level LLVM-C calls: walking a module's functions and globals, rewriting linkage and
//! bodies, and its inline assembly. Used to split an optimized module into codegen units.
use std::ffi::CStr;

use inkwell::llvm_sys::LLVMLinkage;
use inkwell::llvm_sys::LLVMVisibility;
use inkwell::llvm_sys::core as llvm;
use inkwell::llvm_sys::prelude::{LLVMModuleRef, LLVMValueRef};

/// Cut a global for a codegen unit other than the first: appending globals (`llvm.used`,
/// `llvm.global_ctors`...) are deleted, since unit 0 has them, and a defined global becomes an
/// external declaration.
pub(crate) fn strip_unit_global(g: LLVMValueRef) {
    // SAFETY: `g` is a global of a module the caller owns, and no other thread touches the
    // module while it is being cut down.
    unsafe {
        if llvm::LLVMGetLinkage(g) == LLVMLinkage::LLVMAppendingLinkage {
            llvm::LLVMDeleteGlobal(g);
        } else if !llvm::LLVMGetInitializer(g).is_null() {
            llvm::LLVMSetInitializer(g, std::ptr::null_mut());
            llvm::LLVMSetLinkage(g, LLVMLinkage::LLVMExternalLinkage);
            erase_debug_attachment(g);
        }
    }
}

/// Whether a function left in `m` calls `jaic::fiber::SWITCH` or `PREPARE`, which the fiber
/// assembly defines.
pub(crate) fn calls_fiber_routines(m: LLVMModuleRef) -> bool {
    [jaic::fiber::SWITCH, jaic::fiber::PREPARE]
        .iter()
        .any(|routine| {
            let name = std::ffi::CString::new(*routine).expect("no NUL in a routine name");

            // SAFETY: `m` is a live module the caller owns; the name is NUL-terminated.
            unsafe {
                let f = llvm::LLVMGetNamedFunction(m, name.as_ptr());
                !f.is_null() && !llvm::LLVMGetFirstUse(f).is_null()
            }
        })
}

/// The module's inline assembly.
pub(crate) fn module_asm(m: LLVMModuleRef) -> Vec<u8> {
    let mut len = 0usize;

    // SAFETY: `m` is a live module; LLVM returns `len` bytes it owns, copied before returning.
    unsafe {
        let text = llvm::LLVMGetModuleInlineAsm(m, &raw mut len);

        if text.is_null() {
            return Vec::new();
        }

        std::slice::from_raw_parts(text.cast::<u8>(), len).to_vec()
    }
}

pub(crate) fn set_module_asm(m: LLVMModuleRef, text: &[u8]) {
    // SAFETY: `m` is a live module the caller owns; LLVM copies `text`.
    unsafe { llvm::LLVMSetModuleInlineAsm2(m, text.as_ptr().cast(), text.len()) };
}

pub(crate) fn functions(m: LLVMModuleRef) -> Vec<LLVMValueRef> {
    let mut out = Vec::new();

    // SAFETY: `m` is a live module and the walk follows its own function list.
    unsafe {
        let mut f = llvm::LLVMGetFirstFunction(m);

        while !f.is_null() {
            out.push(f);
            f = llvm::LLVMGetNextFunction(f);
        }
    }
    out
}

pub(crate) fn globals(m: LLVMModuleRef) -> Vec<LLVMValueRef> {
    let mut out = Vec::new();

    // SAFETY: `m` is a live module and the walk follows its own global list.
    unsafe {
        let mut g = llvm::LLVMGetFirstGlobal(m);

        while !g.is_null() {
            out.push(g);
            g = llvm::LLVMGetNextGlobal(g);
        }
    }
    out
}

pub(crate) fn is_definition(f: LLVMValueRef) -> bool {
    // SAFETY: every caller passes a function taken from a live module.
    unsafe { llvm::LLVMIsDeclaration(f) == 0 }
}

pub(crate) fn name(v: LLVMValueRef) -> String {
    let mut len = 0usize;

    // SAFETY: `v` is a live value; LLVM returns a name of `len` bytes that outlives this call
    // and is copied before returning.
    unsafe {
        let p = llvm::LLVMGetValueName2(v, &raw mut len);

        if p.is_null() {
            return String::new();
        }

        String::from_utf8_lossy(std::slice::from_raw_parts(p.cast::<u8>(), len)).into_owned()
    }
}

/// Instructions in a function body.
pub(crate) fn weight(f: LLVMValueRef) -> usize {
    let mut n = 0;

    // SAFETY: `f` is a function of a live module and the walk follows its own block and
    // instruction lists.
    unsafe {
        let mut b = llvm::LLVMGetFirstBasicBlock(f);

        while !b.is_null() {
            let mut i = llvm::LLVMGetFirstInstruction(b);

            while !i.is_null() {
                n += 1;
                i = llvm::LLVMGetNextInstruction(i);
            }

            b = llvm::LLVMGetNextBasicBlock(b);
        }
    }
    n
}

/// Make every local definition a hidden external one, so other units can refer to it. Its name gets
/// `suffix`, which keeps it apart from the same definition in another output
/// (`lower::output_suffix`).
pub(crate) fn expose_locals(m: LLVMModuleRef, hidden: bool, suffix: &str) {
    let mut unnamed = 0usize;
    let defs = functions(m)
        .into_iter()
        .filter(|&f| is_definition(f))
        .chain(
            globals(m)
                .into_iter()
                // SAFETY: `g` is a global of the live module `m`.
                .filter(|&g| unsafe { !llvm::LLVMGetInitializer(g).is_null() }),
        );

    for v in defs.collect::<Vec<_>>() {
        // SAFETY: each `v` is a function or global of the live module `m`, collected before any
        // of them is changed; renaming and relinking invalidate none of the others.
        unsafe {
            let linkage = llvm::LLVMGetLinkage(v);

            if !matches!(
                linkage,
                LLVMLinkage::LLVMInternalLinkage | LLVMLinkage::LLVMPrivateLinkage
            ) {
                continue;
            }

            let mut visible = name(v);

            if visible.is_empty() {
                visible = format!("jaic.local.{unnamed}");
                unnamed += 1;
            }

            visible.push_str(suffix);
            llvm::LLVMSetValueName2(v, visible.as_ptr().cast(), visible.len());
            llvm::LLVMSetLinkage(v, LLVMLinkage::LLVMExternalLinkage);

            if hidden {
                llvm::LLVMSetVisibility(v, LLVMVisibility::LLVMHiddenVisibility);
            }
        }
    }
}

/// Turn a function definition into a declaration.
pub(crate) fn strip_body(f: LLVMValueRef) {
    // SAFETY: `f` is a definition in a module the caller owns. The blocks are collected first
    // and every use into them is cut before any is deleted, so none is deleted while
    // referenced, and no block or instruction is used again after its deletion.
    unsafe {
        let mut blocks = Vec::new();
        let mut b = llvm::LLVMGetFirstBasicBlock(f);

        while !b.is_null() {
            blocks.push(b);
            b = llvm::LLVMGetNextBasicBlock(b);
        }

        // Cut every use of an instruction, and point every branch at its own block, so that
        // nothing outside a block refers into it; then delete whole blocks. Erasing the
        // instructions one by one instead moves their debug records onto the next
        // instruction, and from the last one into the context's table of trailing records,
        // keyed by the block's address. Deleting the block leaves that entry behind, and a
        // block that codegen later allocates at the same address picked up another
        // function's variables, which crashed the DWARF writer
        // (`DwarfDebug::finalizeModuleInfo`) at random.
        for &b in &blocks {
            let mut i = llvm::LLVMGetFirstInstruction(b);

            while !i.is_null() {
                let ty = llvm::LLVMTypeOf(i);

                if llvm::LLVMGetTypeKind(ty) != inkwell::llvm_sys::LLVMTypeKind::LLVMVoidTypeKind {
                    llvm::LLVMReplaceAllUsesWith(i, llvm::LLVMGetPoison(ty));
                }

                i = llvm::LLVMGetNextInstruction(i);
            }

            let term = llvm::LLVMGetBasicBlockTerminator(b);

            if !term.is_null() {
                for k in 0..llvm::LLVMGetNumSuccessors(term) {
                    llvm::LLVMSetSuccessor(term, k, b);
                }
            }
        }

        for b in blocks {
            llvm::LLVMDeleteBasicBlock(b);
        }

        llvm::LLVMSetLinkage(f, LLVMLinkage::LLVMExternalLinkage);

        if llvm::LLVMHasPersonalityFn(f) != 0 {
            llvm::LLVMSetPersonalityFn(f, std::ptr::null_mut());
        }

        erase_debug_attachment(f);
    }
}

/// Drop a global's `!dbg` attachment (a declaration may not carry a definition's
/// subprogram).
pub(crate) fn erase_debug_attachment(v: LLVMValueRef) {
    let kind: &CStr = c"dbg";

    // SAFETY: `v` is a global of a live module, so its parent module and context exist; `kind`
    // is a NUL-terminated string whose given length of 3 excludes the terminator.
    unsafe {
        let context = llvm::LLVMGetModuleContext(llvm::LLVMGetGlobalParent(v));
        let id = llvm::LLVMGetMDKindIDInContext(context, kind.as_ptr(), 3);

        llvm::LLVMGlobalEraseMetadata(v, id);
    }
}
