//! The flat IR that `-backend tpde` hands TPDE, and its compiler (`src/jai/`).
//!
//! The types mirror `src/jai/jai_tpde.h` field for field; that header documents what each one
//! means. [`Module`] owns the arrays and [`compile_x64`] compiles them for x86-64, reporting where
//! each function and each [`Op::Loc`] landed; [`Compiled::finish`] adds any debug sections and
//! writes the ELF object file.

use std::ffi::{CStr, c_char};

use crate::sections::{DebugSection, JtDebugSection, RawSections};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Ty {
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
}

impl Ty {
    #[must_use]
    pub const fn bits(self) -> u32 {
        match self {
            Self::I8 => 8,
            Self::I16 => 16,
            Self::I32 | Self::F32 => 32,
            Self::I64 | Self::F64 => 64,
        }
    }

    #[must_use]
    pub const fn is_float(self) -> bool {
        matches!(self, Self::F32 | Self::F64)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ValKind {
    Value,
    Const,
    Slot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Op {
    Bin,
    Un,
    Cmp,
    Select,
    Conv,
    Load,
    Store,
    Sym,
    Call,
    Overflow,
    AtomicLoad,
    AtomicStore,
    AtomicRmw,
    CmpXchg,
    CheckNull,
    CheckZero,
    CheckBounds,
    DebugTrap,
    Loc,
    Br,
    CondBr,
    Switch,
    Ret,
    Trap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Bin {
    Add,
    Sub,
    Mul,
    UDiv,
    SDiv,
    URem,
    SRem,
    And,
    Or,
    Xor,
    Shl,
    LShr,
    AShr,
    RotL,
    RotR,
    FAdd,
    FSub,
    FMul,
    FDiv,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Un {
    Neg,
    Not,
    FNeg,
    Sqrt,
    FAbs,
    PopCnt,
    Ctlz,
    Cttz,
    BSwap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Cmp {
    Eq,
    Ne,
    SLt,
    SLe,
    SGt,
    SGe,
    ULt,
    ULe,
    UGt,
    UGe,
    FEq,
    FNe,
    FLt,
    FLe,
    FGt,
    FGe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Conv {
    Trunc,
    ZExt,
    SExt,
    FToS,
    FToU,
    SToF,
    UToF,
    FExt,
    FTrunc,
    Bitcast,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Overflow {
    SAdd,
    UAdd,
    SSub,
    USub,
    SMul,
    UMul,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Atomic {
    Xchg,
    Add,
    Sub,
    And,
    Or,
    Xor,
}

pub const CALL_VARARG: u8 = 1;
pub const CALL_INDIRECT: u8 = 2;
/// The callee returns an x87 `long double` in st(0), stored to the operand after the arguments.
pub const CALL_X87: u8 = 4;

/// A return of the x87 `long double` at the one operand, in st(0).
pub const RET_X87: u8 = 1;

pub const SYM_DATA: u32 = 1;
pub const SYM_DEFINED: u32 = 2;
pub const SYM_GLOBAL: u32 = 4;
pub const SYM_HIDDEN: u32 = 8;

/// No symbol (a check with no file name, or no check handler).
pub const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Val {
    pub bits: u64,
    pub align: u32,
    pub ty: Ty,
    pub kind: ValKind,
    pub pad: [u8; 2],
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Inst {
    pub imm: u64,
    pub refs: u32,
    pub aux: u32,
    pub aux2: u32,
    pub nops: u16,
    pub nres: u8,
    pub op: Op,
    /// The [`Bin`], [`Un`], [`Cmp`], [`Conv`], [`Overflow`] or [`Atomic`] as a byte.
    pub sub: u8,
    pub ty: Ty,
    pub flags: u8,
    pub pad: u8,
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Case {
    pub value: u64,
    pub block: u32,
    pub pad: u32,
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Block {
    pub first_inst: u32,
    pub ninsts: u32,
    pub first_succ: u32,
    pub nsuccs: u32,
}

/// How an argument or parameter travels: with a nonzero size, it is the address of a C aggregate
/// copied to the argument area (`byval`); otherwise as its value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct ArgAttr {
    pub size: u32,
    pub align: u32,
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Func {
    pub sym: u32,
    pub first_block: u32,
    pub nblocks: u32,
    pub first_val: u32,
    pub nvals: u32,
    pub nparams: u32,
    /// The first of [`Module::arg_attrs`] for the parameters, or [`NONE`].
    pub first_param_attr: u32,
    pub has_calls: u8,
    pub pad: [u8; 3],
}

impl Default for Func {
    fn default() -> Func {
        Func {
            sym: 0,
            first_block: 0,
            nblocks: 0,
            first_val: 0,
            nvals: 0,
            nparams: 0,
            first_param_attr: NONE,
            has_calls: 0,
            pad: [0; 3],
        }
    }
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Reloc {
    pub offset: u64,
    pub addend: i64,
    pub sym: u32,
    pub pad: u32,
}

/// A symbol: its name is a range of [`Module::names`].
#[derive(Clone, Copy, Debug)]
pub struct Sym {
    pub name: (u32, u32),
    pub flags: u32,
}

/// A data object: its bytes are a range of [`Module::bytes`], or zero when `None`.
#[derive(Clone, Copy, Debug)]
pub struct Data {
    pub bytes: Option<(u32, u32)>,
    pub size: u64,
    pub sym: u32,
    pub align: u32,
    pub first_reloc: u32,
    pub nrelocs: u32,
    pub read_only: bool,
    /// The bytes are a function's machine code, placed with the functions; its symbol is a
    /// function's, and it has no relocations.
    pub code: bool,
}

/// A module, in arrays: what `JtModule` points into.
#[derive(Debug)]
pub struct Module {
    pub names: Vec<u8>,
    pub bytes: Vec<u8>,
    pub syms: Vec<Sym>,
    pub funcs: Vec<Func>,
    pub blocks: Vec<Block>,
    pub succs: Vec<u32>,
    pub insts: Vec<Inst>,
    pub refs: Vec<u32>,
    pub vals: Vec<Val>,
    pub cases: Vec<Case>,
    pub data: Vec<Data>,
    pub relocs: Vec<Reloc>,
    /// Per argument of a call ([`Inst::aux2`]) or parameter ([`Func::first_param_attr`]).
    pub arg_attrs: Vec<ArgAttr>,
    pub check_handler: u32,
    pub null_fail: u32,
    pub reason_divide_by_zero: u32,
    pub reason_bounds: u32,
}

/// A function's place in the object's text section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct FuncRange {
    pub offset: u64,
    pub size: u64,
}

/// Where an [`Op::Loc`] landed: its text offset, its function and the location index it carried
/// in [`Inst::imm`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Line {
    pub offset: u64,
    pub func: u32,
    pub loc: u32,
}

/// A compiled module whose object file is not written yet.
#[derive(Debug)]
pub struct Compiled {
    raw: *mut JtCompiler,
    /// In [`Module::funcs`] order.
    pub ranges: Vec<FuncRange>,
    pub lines: Vec<Line>,
}

#[repr(C)]
struct JtSym {
    name: *const c_char,
    len: u32,
    flags: u32,
}

#[repr(C)]
struct JtData {
    bytes: *const u8,
    size: u64,
    sym: u32,
    align: u32,
    first_reloc: u32,
    nrelocs: u32,
    read_only: u8,
    code: u8,
    pad: [u8; 6],
}

#[repr(C)]
struct JtModule {
    syms: *const JtSym,
    funcs: *const Func,
    blocks: *const Block,
    succs: *const u32,
    insts: *const Inst,
    refs: *const u32,
    vals: *const Val,
    cases: *const Case,
    data: *const JtData,
    relocs: *const Reloc,
    arg_attrs: *const ArgAttr,
    nsyms: u32,
    nfuncs: u32,
    ndata: u32,
    check_handler: u32,
    null_fail: u32,
    reason_divide_by_zero: u32,
    reason_bounds: u32,
}

#[repr(C)]
#[derive(Debug)]
struct JtCompiler {
    _private: [u8; 0],
}

/// Whether this build of the crate has TPDE's compiler: it is built for x86-64 Linux only.
pub const AVAILABLE: bool = cfg!(tpde_native);

#[cfg(tpde_native)]
use std::ffi::c_void;

#[cfg(tpde_native)]
unsafe extern "C" {
    fn jt_compile_x64(module: *const JtModule, error: *mut *mut c_char) -> *mut JtCompiler;
    fn jt_func_ranges(c: *const JtCompiler, count: *mut usize) -> *const FuncRange;
    fn jt_lines(c: *const JtCompiler, count: *mut usize) -> *const Line;

    fn jt_add_debug(
        c: *mut JtCompiler,
        sections: *const JtDebugSection,
        count: usize,
        error: *mut *mut c_char,
    ) -> i32;

    fn jt_finish(c: *mut JtCompiler, size: *mut usize) -> *mut u8;
    fn jt_discard(c: *mut JtCompiler);
    fn jt_free(p: *mut c_void);
}

/// What stands in for the compiler where it is not built (anything but x86-64 Linux):
/// [`compile_x64`] fails before it could call any of these.
#[cfg(not(tpde_native))]
mod absent {
    use std::ffi::{c_char, c_void};

    use super::{FuncRange, JtCompiler, JtDebugSection, JtModule, Line};

    pub(super) unsafe fn jt_compile_x64(
        _: *const JtModule,
        _: *mut *mut c_char,
    ) -> *mut JtCompiler {
        unreachable!("compile_x64 refuses first")
    }

    pub(super) unsafe fn jt_func_ranges(_: *const JtCompiler, _: *mut usize) -> *const FuncRange {
        unreachable!("compile_x64 refuses first")
    }

    pub(super) unsafe fn jt_lines(_: *const JtCompiler, _: *mut usize) -> *const Line {
        unreachable!("compile_x64 refuses first")
    }

    pub(super) unsafe fn jt_add_debug(
        _: *mut JtCompiler,
        _: *const JtDebugSection,
        _: usize,
        _: *mut *mut c_char,
    ) -> i32 {
        unreachable!("compile_x64 refuses first")
    }

    pub(super) unsafe fn jt_finish(_: *mut JtCompiler, _: *mut usize) -> *mut u8 {
        unreachable!("compile_x64 refuses first")
    }

    pub(super) unsafe fn jt_discard(_: *mut JtCompiler) {
    }

    pub(super) unsafe fn jt_free(_: *mut c_void) {
    }
}

#[cfg(not(tpde_native))]
use absent::{
    jt_add_debug, jt_compile_x64, jt_discard, jt_finish, jt_free, jt_func_ranges, jt_lines,
};

/// Copy `count` items from a C array that may be null when empty.
///
/// # Safety
/// `ptr` points to `count` initialized items, or `count` is 0.
unsafe fn copy<T: Copy>(ptr: *const T, count: usize) -> Vec<T> {
    if count == 0 {
        return Vec::new();
    }

    // SAFETY: the caller's contract.
    unsafe { std::slice::from_raw_parts(ptr, count) }.to_vec()
}

/// Take a message from C, released with `jt_free`, or `fallback` when there is none.
///
/// # Safety
/// `error` is null or a NUL-terminated string from `malloc` that is not used again.
unsafe fn take_message(error: *mut c_char, fallback: &str) -> String {
    if error.is_null() {
        return fallback.into();
    }

    // SAFETY: the caller's contract.
    let message = unsafe { CStr::from_ptr(error) }
        .to_string_lossy()
        .into_owned();

    // SAFETY: as above; released once.
    unsafe { jt_free(error.cast()) };
    message
}

/// Compile `module` for x86-64.
///
/// # Errors
/// TPDE's message when it cannot compile a function, such as a call that passes more than the
/// registers hold.
///
/// # Panics
/// When a name or byte range lies outside [`Module::names`] or [`Module::bytes`].
pub fn compile_x64(module: &Module) -> Result<Compiled, String> {
    if !AVAILABLE {
        return Err(
            "this jaic was built without TPDE's compiler: it is built for x86-64 Linux only".into(),
        );
    }

    let syms: Vec<JtSym> = module
        .syms
        .iter()
        .map(|s| {
            let name = &module.names[s.name.0 as usize..(s.name.0 + s.name.1) as usize];

            JtSym {
                name: name.as_ptr().cast(),
                len: s.name.1,
                flags: s.flags,
            }
        })
        .collect();
    let data: Vec<JtData> = module
        .data
        .iter()
        .map(|d| JtData {
            bytes: d.bytes.map_or(std::ptr::null(), |(start, len)| {
                module.bytes[start as usize..(start + len) as usize].as_ptr()
            }),
            size: d.size,
            sym: d.sym,
            align: d.align,
            first_reloc: d.first_reloc,
            nrelocs: d.nrelocs,
            read_only: u8::from(d.read_only),
            code: u8::from(d.code),
            pad: [0; 6],
        })
        .collect();
    let count = |n: usize| u32::try_from(n).expect("module larger than 4G entries");
    let raw = JtModule {
        syms: syms.as_ptr(),
        funcs: module.funcs.as_ptr(),
        blocks: module.blocks.as_ptr(),
        succs: module.succs.as_ptr(),
        insts: module.insts.as_ptr(),
        refs: module.refs.as_ptr(),
        vals: module.vals.as_ptr(),
        cases: module.cases.as_ptr(),
        data: data.as_ptr(),
        relocs: module.relocs.as_ptr(),
        arg_attrs: module.arg_attrs.as_ptr(),
        nsyms: count(syms.len()),
        nfuncs: count(module.funcs.len()),
        ndata: count(data.len()),
        check_handler: module.check_handler,
        null_fail: module.null_fail,
        reason_divide_by_zero: module.reason_divide_by_zero,
        reason_bounds: module.reason_bounds,
    };
    let mut error = std::ptr::null_mut();
    // SAFETY: every pointer in `raw` borrows a live array of the length beside it; the compiler
    // reads them only during this call.
    let compiler = unsafe { jt_compile_x64(&raw const raw, &raw mut error) };

    if compiler.is_null() {
        // SAFETY: set by `jt_compile_x64` on failure.
        return Err(unsafe { take_message(error, "TPDE could not compile the module") });
    }

    let (mut nranges, mut nlines) = (0, 0);
    // SAFETY: the compiler is live until `jt_finish`; each array has the length it reports.
    let ranges = unsafe { copy(jt_func_ranges(compiler, &raw mut nranges), nranges) };
    // SAFETY: as for the ranges.
    let lines = unsafe { copy(jt_lines(compiler, &raw mut nlines), nlines) };

    Ok(Compiled {
        raw: compiler,
        ranges,
        lines,
    })
}

impl Compiled {
    /// Add `debug` to the object and write it.
    ///
    /// # Errors
    /// When a relocation is out of its section or names no symbol or section, or memory runs out.
    pub fn finish(self, debug: &[DebugSection]) -> Result<Vec<u8>, String> {
        let this = std::mem::ManuallyDrop::new(self);
        let compiler = this.raw;
        let raw = RawSections::new(debug);
        let mut error = std::ptr::null_mut();

        // SAFETY: the compiler is live (not finished or discarded); each section borrows live
        // arrays of the lengths beside them, read only during this call.
        if unsafe { jt_add_debug(compiler, raw.as_ptr(), raw.len(), &raw mut error) } != 0 {
            // SAFETY: the compiler is released once; `error` was set by `jt_add_debug`.
            unsafe { jt_discard(compiler) };
            // SAFETY: as above.
            return Err(unsafe { take_message(error, "could not add debug information") });
        }

        let mut size = 0;
        // SAFETY: releases the compiler; the bytes come from `malloc` and are released once.
        let bytes = unsafe { jt_finish(compiler, &raw mut size) };

        if bytes.is_null() {
            return Err("out of memory writing the object file".into());
        }

        // SAFETY: `jt_finish` returned `size` initialized bytes.
        let object = unsafe { copy(bytes, size) };

        // SAFETY: the bytes came from `malloc` and are not used again.
        unsafe { jt_free(bytes.cast()) };
        Ok(object)
    }
}

impl Drop for Compiled {
    fn drop(&mut self) {
        // SAFETY: a compiler not finished, released once.
        unsafe { jt_discard(self.raw) };
    }
}

#[cfg(all(test, tpde_native))]
mod tests {
    use super::*;
    use crate::{DebugReloc, RelocTarget};

    fn val(kind: ValKind, ty: Ty, bits: u64) -> Val {
        Val {
            bits,
            align: 0,
            ty,
            kind,
            pad: [0; 2],
        }
    }

    fn inst(op: Op, sub: u8, ty: Ty, refs: u32, nops: u16, nres: u8) -> Inst {
        Inst {
            imm: 0,
            refs,
            aux: 0,
            aux2: 0,
            nops,
            nres,
            op,
            sub,
            ty,
            flags: 0,
            pad: 0,
        }
    }

    /// `add(a, b) = a + b * 3`, as one block.
    #[test]
    fn compiles_a_function() {
        let module = Module {
            names: b"add".to_vec(),
            bytes: Vec::new(),
            syms: vec![Sym {
                name: (0, 3),
                flags: SYM_DEFINED | SYM_GLOBAL,
            }],
            funcs: vec![Func {
                sym: 0,
                first_block: 0,
                nblocks: 1,
                first_val: 0,
                nvals: 5,
                nparams: 2,
                ..Func::default()
            }],
            blocks: vec![Block {
                first_inst: 0,
                ninsts: 3,
                first_succ: 0,
                nsuccs: 0,
            }],
            succs: Vec::new(),
            insts: vec![
                inst(Op::Bin, Bin::Mul as u8, Ty::I64, 0, 2, 1),
                inst(Op::Bin, Bin::Add as u8, Ty::I64, 3, 2, 1),
                inst(Op::Ret, 0, Ty::I64, 6, 1, 0),
            ],
            refs: vec![1, 2, 3, 0, 3, 4, 4],
            vals: vec![
                val(ValKind::Value, Ty::I64, 0),
                val(ValKind::Value, Ty::I64, 0),
                val(ValKind::Const, Ty::I64, 3),
                val(ValKind::Value, Ty::I64, 0),
                val(ValKind::Value, Ty::I64, 0),
            ],
            cases: Vec::new(),
            data: Vec::new(),
            relocs: Vec::new(),
            arg_attrs: Vec::new(),
            check_handler: NONE,
            null_fail: NONE,
            reason_divide_by_zero: 0,
            reason_bounds: 0,
        };
        let out = compile_x64(&module).unwrap();

        assert_eq!(out.ranges.len(), 1);
        assert!(out.ranges[0].size > 0);
        let object = out
            .finish(&[DebugSection {
                name: ".debug_x",
                bytes: vec![0; 8],
                relocs: vec![DebugReloc {
                    offset: 0,
                    size: 8,
                    target: RelocTarget::Symbol(0),
                    addend: 0,
                }],
            }])
            .unwrap();

        assert_eq!(&object[..4], b"\x7fELF");
        assert!(object.windows(9).any(|w| w == b".debug_x\0"));
    }
}
