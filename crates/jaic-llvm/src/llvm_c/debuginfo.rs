//! Debug-info metadata through the LLVM-C `DIBuilder` API, which inkwell's wrappers cannot
//! drive (forward-declared struct types, LLVM 19+ debug records). The handles are the
//! module-level contract in [`super`]. See `docs/targets/debug-info.md`.
use std::ffi::c_char;

use inkwell::basic_block::BasicBlock;
use inkwell::builder::Builder;
use inkwell::context::{AsContextRef, Context};
use inkwell::llvm_sys::debuginfo as di;
use inkwell::llvm_sys::prelude::{LLVMDIBuilderRef, LLVMMetadataRef};
use inkwell::module::Module;
use inkwell::values::{AsValueRef, FunctionValue, GlobalValue, PointerValue};

type Md = LLVMMetadataRef;

/// Thin wrappers over the LLVM-C `DIBuilder` functions the debug-info pass uses.
fn s(text: &str) -> (*const c_char, usize) {
    (text.as_ptr().cast::<c_char>(), text.len())
}

pub(crate) fn file(b: LLVMDIBuilderRef, name: &str, dir: &str) -> Md {
    let (n, nl) = s(name);
    let (d, dl) = s(dir);

    // SAFETY: `b` is a live DIBuilder; the name and directory are (pointer, length) pairs that
    // LLVM copies, so they need no terminator and may be dropped after the call.
    unsafe { di::LLVMDIBuilderCreateFile(b, n, nl, d, dl) }
}

pub(crate) fn compile_unit(b: LLVMDIBuilderRef, file: Md, optimized: bool) -> Md {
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
pub(crate) struct FunctionDesc<'a> {
    pub file: Md,
    pub name: &'a str,
    pub linkage: &'a str,
    pub line: u32,
    pub ty: Md,
    pub local: bool,
    pub optimized: bool,
}

pub(crate) fn function(b: LLVMDIBuilderRef, desc: &FunctionDesc) -> Md {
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

pub(crate) fn subroutine_type(b: LLVMDIBuilderRef, file: Md) -> Md {
    let mut params: [Md; 1] = [std::ptr::null_mut()];
    // SAFETY: `b` and `file` are live; `params` is one null entry (an unspecified return type)
    // that outlives the call.
    unsafe { di::LLVMDIBuilderCreateSubroutineType(b, file, params.as_mut_ptr(), 1, 0) }
}

pub(crate) fn lexical_block(b: LLVMDIBuilderRef, scope: Md, file: Md, line: u32, col: u32) -> Md {
    // SAFETY: `b`, `scope` and `file` are live metadata of one builder.
    unsafe { di::LLVMDIBuilderCreateLexicalBlock(b, scope, file, line, col) }
}

pub(crate) fn location(ctx: &Context, line: u32, col: u32, scope: Md) -> Md {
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

pub(crate) fn set_location(builder: &Builder, loc: Md) {
    // SAFETY: `builder` is a live builder and `loc` is debug-location metadata of its context.
    unsafe { inkwell::llvm_sys::core::LLVMSetCurrentDebugLocation2(builder.as_mut_ptr(), loc) }
}

pub(crate) fn set_subprogram(function: FunctionValue, sp: Md) {
    // SAFETY: `function` is a live function and `sp` the subprogram metadata of the module's
    // builder.
    unsafe { di::LLVMSetSubprogram(function.as_value_ref(), sp) }
}

pub(crate) fn basic(b: LLVMDIBuilderRef, name: &str, bits: u64, encoding: u32) -> Md {
    let (n, nl) = s(name);
    // SAFETY: `b` is a live DIBuilder; the name is a (pointer, length) pair that LLVM copies.
    unsafe { di::LLVMDIBuilderCreateBasicType(b, n, nl, bits, encoding, 0) }
}

pub(crate) fn pointer(b: LLVMDIBuilderRef, pointee: Md, name: &str) -> Md {
    let (n, nl) = s(name);
    // SAFETY: `b` is a live DIBuilder and `pointee` its metadata; the name is a (pointer,
    // length) pair that LLVM copies.
    unsafe { di::LLVMDIBuilderCreatePointerType(b, pointee, 64, 0, 0, n, nl) }
}

pub(crate) fn typedef(b: LLVMDIBuilderRef, ty: Md, name: &str, file: Md, scope: Md) -> Md {
    let (n, nl) = s(name);
    // SAFETY: `b`, `ty`, `file` and `scope` are live metadata of one builder; the name is a
    // (pointer, length) pair that LLVM copies.
    unsafe { di::LLVMDIBuilderCreateTypedef(b, ty, n, nl, file, 0, scope, 0) }
}

/// The scope a piece of metadata belongs to and the file it is declared in.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub scope: Md,
    pub file: Md,
}

/// A type's size and alignment, in bits.
#[derive(Clone, Copy)]
pub(crate) struct Layout {
    pub bits: u64,
    pub align_bits: u32,
}

/// What `global_variable` describes.
#[derive(Clone, Copy)]
pub(crate) struct GlobalVar<'a> {
    pub place: Place,
    pub name: &'a str,
    pub linkage: &'a str,
    pub line: u32,
    pub ty: Md,
    pub local: bool,
    pub expr: Md,
}

pub(crate) fn forward_struct(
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

pub(crate) fn member(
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

pub(crate) fn composite(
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

pub(crate) fn replace(temp: Md, real: Md) {
    // SAFETY: `temp` is a replaceable forward declaration from `forward_struct` and `real` the
    // finished type of the same builder.
    unsafe { di::LLVMMetadataReplaceAllUsesWith(temp, real) }
}

pub(crate) fn array(b: LLVMDIBuilderRef, elem: Md, count: u64, bits: u64, align_bits: u32) -> Md {
    // SAFETY: `b` and `elem` are live; the subrange and the one-element array of it outlive the
    // call.
    unsafe {
        let mut sub = [di::LLVMDIBuilderGetOrCreateSubrange(b, 0, count as i64)];
        di::LLVMDIBuilderCreateArrayType(b, bits, align_bits, elem, sub.as_mut_ptr(), 1)
    }
}

pub(crate) fn enumeration(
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

pub(crate) fn expression(b: LLVMDIBuilderRef, ops: &mut [u64]) -> Md {
    // SAFETY: `b` is a live DIBuilder and `ops` a live slice whose length is passed as the
    // count.
    unsafe { di::LLVMDIBuilderCreateExpression(b, ops.as_mut_ptr(), ops.len()) }
}

pub(crate) fn variable(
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

pub(crate) fn declare(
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

pub(crate) fn global_variable(b: LLVMDIBuilderRef, var: &GlobalVar) -> Md {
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

pub(crate) fn attach_global(global: GlobalValue, kind: u32, gve: Md) {
    // SAFETY: `global` is a live global of the module and `gve` its global-variable-expression
    // metadata.
    unsafe { inkwell::llvm_sys::core::LLVMGlobalSetMetadata(global.as_value_ref(), kind, gve) }
}

pub(crate) fn create(module: &Module) -> LLVMDIBuilderRef {
    // SAFETY: `module` is a live module; the builder lives until `dispose`.
    unsafe { di::LLVMCreateDIBuilder(module.as_mut_ptr()) }
}

pub(crate) fn finalize(b: LLVMDIBuilderRef) {
    // SAFETY: `b` is a live DIBuilder that has not been disposed.
    unsafe { di::LLVMDIBuilderFinalize(b) }
}

pub(crate) fn dispose(b: LLVMDIBuilderRef) {
    // SAFETY: `b` is a live DIBuilder, and no metadata it made is used afterwards.
    unsafe { di::LLVMDisposeDIBuilder(b) }
}
