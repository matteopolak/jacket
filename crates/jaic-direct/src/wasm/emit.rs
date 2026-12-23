//! The wasm instructions the lowering uses, written through one trait with two implementations:
//! [`Bin`] encodes the function body (LEB128 immediates, the opcodes of the WebAssembly core
//! specification, relocated fields padded to their full width as the linking conventions want),
//! and [`Text`] prints the assembly LLVM's wasm assembler reads.
//!
//! A function is [`Emit::start`]ed with its signature, its code emitted, and [`Emit::finish`]ed
//! with the locals it used beyond its parameters (they are only known at the end). Every
//! relocated field is a symbol reference; the binary one is a [`CodeReloc`] at the field's offset
//! within the body, which is the bytes one `append` to the code section receives (the locals
//! vector, the code and the final `end`; the writer adds the size in front).
//!
//! Pointer-sized immediates (`i32.const sym` or `i64.const sym`) and memory offsets follow the
//! memory's width, chosen when the emitter is made.
use std::fmt::Write;

use jaic_asm::CodeReloc;
use jaic_object::{RelocKind, SymId, WasmTy};

use super::simd::{Simd, SimdMem};

macro_rules! ops {
    ($($name:ident = $code:expr, $text:literal;)*) => {
        /// The instructions without immediates.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Op {
            $(#[doc = concat!("`", $text, "`")] $name,)*
        }

        impl Op {
            /// The opcode; `0xfc00 | n` is the prefixed opcode `0xfc n`.
            pub fn code(self) -> u32 {
                match self {
                    $(Op::$name => $code,)*
                }
            }

            /// The mnemonic.
            pub fn name(self) -> &'static str {
                match self {
                    $(Op::$name => $text,)*
                }
            }
        }
    };
}

ops! {
    I32Eqz = 0x45, "i32.eqz"; I32Eq = 0x46, "i32.eq"; I32Ne = 0x47, "i32.ne";
    I32LtS = 0x48, "i32.lt_s"; I32LtU = 0x49, "i32.lt_u"; I32GtS = 0x4a, "i32.gt_s";
    I32GtU = 0x4b, "i32.gt_u"; I32LeS = 0x4c, "i32.le_s"; I32LeU = 0x4d, "i32.le_u";
    I32GeS = 0x4e, "i32.ge_s"; I32GeU = 0x4f, "i32.ge_u";
    I64Eqz = 0x50, "i64.eqz"; I64Eq = 0x51, "i64.eq"; I64Ne = 0x52, "i64.ne";
    I64LtS = 0x53, "i64.lt_s"; I64LtU = 0x54, "i64.lt_u"; I64GtS = 0x55, "i64.gt_s";
    I64GtU = 0x56, "i64.gt_u"; I64LeS = 0x57, "i64.le_s"; I64LeU = 0x58, "i64.le_u";
    I64GeS = 0x59, "i64.ge_s"; I64GeU = 0x5a, "i64.ge_u";
    F32Eq = 0x5b, "f32.eq"; F32Ne = 0x5c, "f32.ne"; F32Lt = 0x5d, "f32.lt";
    F32Gt = 0x5e, "f32.gt"; F32Le = 0x5f, "f32.le"; F32Ge = 0x60, "f32.ge";
    F64Eq = 0x61, "f64.eq"; F64Ne = 0x62, "f64.ne"; F64Lt = 0x63, "f64.lt";
    F64Gt = 0x64, "f64.gt"; F64Le = 0x65, "f64.le"; F64Ge = 0x66, "f64.ge";
    I32Clz = 0x67, "i32.clz"; I32Ctz = 0x68, "i32.ctz"; I32Popcnt = 0x69, "i32.popcnt";
    I32Add = 0x6a, "i32.add"; I32Sub = 0x6b, "i32.sub"; I32Mul = 0x6c, "i32.mul";
    I32DivS = 0x6d, "i32.div_s"; I32DivU = 0x6e, "i32.div_u"; I32RemS = 0x6f, "i32.rem_s";
    I32RemU = 0x70, "i32.rem_u"; I32And = 0x71, "i32.and"; I32Or = 0x72, "i32.or";
    I32Xor = 0x73, "i32.xor"; I32Shl = 0x74, "i32.shl"; I32ShrS = 0x75, "i32.shr_s";
    I32ShrU = 0x76, "i32.shr_u"; I32Rotl = 0x77, "i32.rotl"; I32Rotr = 0x78, "i32.rotr";
    I64Clz = 0x79, "i64.clz"; I64Ctz = 0x7a, "i64.ctz"; I64Popcnt = 0x7b, "i64.popcnt";
    I64Add = 0x7c, "i64.add"; I64Sub = 0x7d, "i64.sub"; I64Mul = 0x7e, "i64.mul";
    I64DivS = 0x7f, "i64.div_s"; I64DivU = 0x80, "i64.div_u"; I64RemS = 0x81, "i64.rem_s";
    I64RemU = 0x82, "i64.rem_u"; I64And = 0x83, "i64.and"; I64Or = 0x84, "i64.or";
    I64Xor = 0x85, "i64.xor"; I64Shl = 0x86, "i64.shl"; I64ShrS = 0x87, "i64.shr_s";
    I64ShrU = 0x88, "i64.shr_u"; I64Rotl = 0x89, "i64.rotl"; I64Rotr = 0x8a, "i64.rotr";
    F32Abs = 0x8b, "f32.abs"; F32Neg = 0x8c, "f32.neg"; F32Ceil = 0x8d, "f32.ceil";
    F32Floor = 0x8e, "f32.floor"; F32Trunc = 0x8f, "f32.trunc"; F32Nearest = 0x90, "f32.nearest";
    F32Sqrt = 0x91, "f32.sqrt"; F32Add = 0x92, "f32.add"; F32Sub = 0x93, "f32.sub";
    F32Mul = 0x94, "f32.mul"; F32Div = 0x95, "f32.div"; F32Min = 0x96, "f32.min";
    F32Max = 0x97, "f32.max"; F32Copysign = 0x98, "f32.copysign";
    F64Abs = 0x99, "f64.abs"; F64Neg = 0x9a, "f64.neg"; F64Ceil = 0x9b, "f64.ceil";
    F64Floor = 0x9c, "f64.floor"; F64Trunc = 0x9d, "f64.trunc"; F64Nearest = 0x9e, "f64.nearest";
    F64Sqrt = 0x9f, "f64.sqrt"; F64Add = 0xa0, "f64.add"; F64Sub = 0xa1, "f64.sub";
    F64Mul = 0xa2, "f64.mul"; F64Div = 0xa3, "f64.div"; F64Min = 0xa4, "f64.min";
    F64Max = 0xa5, "f64.max"; F64Copysign = 0xa6, "f64.copysign";
    I32WrapI64 = 0xa7, "i32.wrap_i64";
    I64ExtendI32S = 0xac, "i64.extend_i32_s"; I64ExtendI32U = 0xad, "i64.extend_i32_u";
    F32ConvertI32S = 0xb2, "f32.convert_i32_s"; F32ConvertI32U = 0xb3, "f32.convert_i32_u";
    F32ConvertI64S = 0xb4, "f32.convert_i64_s"; F32ConvertI64U = 0xb5, "f32.convert_i64_u";
    F32DemoteF64 = 0xb6, "f32.demote_f64";
    F64ConvertI32S = 0xb7, "f64.convert_i32_s"; F64ConvertI32U = 0xb8, "f64.convert_i32_u";
    F64ConvertI64S = 0xb9, "f64.convert_i64_s"; F64ConvertI64U = 0xba, "f64.convert_i64_u";
    F64PromoteF32 = 0xbb, "f64.promote_f32";
    I32ReinterpretF32 = 0xbc, "i32.reinterpret_f32"; I64ReinterpretF64 = 0xbd, "i64.reinterpret_f64";
    F32ReinterpretI32 = 0xbe, "f32.reinterpret_i32"; F64ReinterpretI64 = 0xbf, "f64.reinterpret_i64";
    I32Extend8S = 0xc0, "i32.extend8_s"; I32Extend16S = 0xc1, "i32.extend16_s";
    I64Extend8S = 0xc2, "i64.extend8_s"; I64Extend16S = 0xc3, "i64.extend16_s";
    I64Extend32S = 0xc4, "i64.extend32_s";
    I32TruncSatF32S = 0xfc00, "i32.trunc_sat_f32_s"; I32TruncSatF32U = 0xfc01, "i32.trunc_sat_f32_u";
    I32TruncSatF64S = 0xfc02, "i32.trunc_sat_f64_s"; I32TruncSatF64U = 0xfc03, "i32.trunc_sat_f64_u";
    I64TruncSatF32S = 0xfc04, "i64.trunc_sat_f32_s"; I64TruncSatF32U = 0xfc05, "i64.trunc_sat_f32_u";
    I64TruncSatF64S = 0xfc06, "i64.trunc_sat_f64_s"; I64TruncSatF64U = 0xfc07, "i64.trunc_sat_f64_u";
    Drop = 0x1a, "drop"; Unreachable = 0x00, "unreachable";
    Return = 0x0f, "return";
}

macro_rules! mems {
    ($($name:ident = $code:expr, $align:expr, $text:literal;)*) => {
        /// The loads and stores.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Mem {
            $(#[doc = concat!("`", $text, "`")] $name,)*
        }

        impl Mem {
            /// The opcode.
            pub fn code(self) -> u8 {
                match self {
                    $(Mem::$name => $code,)*
                }
            }

            /// The natural alignment, as a power of two.
            pub fn align(self) -> u8 {
                match self {
                    $(Mem::$name => $align,)*
                }
            }

            /// The mnemonic.
            pub fn name(self) -> &'static str {
                match self {
                    $(Mem::$name => $text,)*
                }
            }
        }
    };
}

mems! {
    I32Load = 0x28, 2, "i32.load"; I64Load = 0x29, 3, "i64.load";
    F32Load = 0x2a, 2, "f32.load"; F64Load = 0x2b, 3, "f64.load";
    I32Load8S = 0x2c, 0, "i32.load8_s"; I32Load8U = 0x2d, 0, "i32.load8_u";
    I32Load16S = 0x2e, 1, "i32.load16_s"; I32Load16U = 0x2f, 1, "i32.load16_u";
    I64Load8U = 0x31, 0, "i64.load8_u"; I64Load16U = 0x33, 1, "i64.load16_u";
    I64Load32U = 0x35, 2, "i64.load32_u";
    I32Store = 0x36, 2, "i32.store"; I64Store = 0x37, 3, "i64.store";
    F32Store = 0x38, 2, "f32.store"; F64Store = 0x39, 3, "f64.store";
    I32Store8 = 0x3a, 0, "i32.store8"; I32Store16 = 0x3b, 1, "i32.store16";
    I64Store8 = 0x3c, 0, "i64.store8"; I64Store16 = 0x3d, 1, "i64.store16";
    I64Store32 = 0x3e, 2, "i64.store32";
}

/// The text name of a value type.
pub fn ty_name(ty: WasmTy) -> &'static str {
    match ty {
        WasmTy::I32 => "i32",
        WasmTy::I64 => "i64",
        WasmTy::F32 => "f32",
        WasmTy::F64 => "f64",
    }
}

/// The binary code of a value type.
pub fn ty_code(ty: WasmTy) -> u8 {
    match ty {
        WasmTy::I32 => 0x7f,
        WasmTy::I64 => 0x7e,
        WasmTy::F32 => 0x7d,
        WasmTy::F64 => 0x7c,
    }
}

/// A function type: what `call_indirect` names.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct FuncType {
    pub params: Vec<WasmTy>,
    pub results: Vec<WasmTy>,
}

/// The wasm instructions, one method per form the lowering uses.
///
/// What the lowering may assume: each method emits one instruction, in the order called
/// (`f32_const` and `f64_const` of a value that is not finite: two). What the emitter may
/// assume: the code is well typed.
pub trait Emit {
    /// Bytes of code so far, from after the locals (`Text`: 0, it has no addresses).
    fn pos(&self) -> u32;

    /// After [`Emit::finish`]: where the code starts in the finished body, after the locals.
    fn body_start(&self) -> u32;

    /// Starts the function `sym` of the given signature, after [`Emit::clear`].
    fn start(&mut self, sym: SymId, params: &[WasmTy], results: &[WasmTy]);

    fn op(&mut self, op: Op);
    fn i32_const(&mut self, v: i32);
    fn i64_const(&mut self, v: i64);

    /// `f32.const`; a value that is not finite is `i32.const` and `f32.reinterpret_i32`.
    fn f32_const(&mut self, bits: u32);

    /// `f64.const`; a value that is not finite is `i64.const` and `f64.reinterpret_i64`.
    fn f64_const(&mut self, bits: u64);

    /// `select` of two values of `ty` by an `i32` on top.
    fn select(&mut self, ty: WasmTy);

    fn local_get(&mut self, i: u32);
    fn local_set(&mut self, i: u32);
    fn local_tee(&mut self, i: u32);

    /// `global.get` of the global `sym` (`__stack_pointer`).
    fn global_get(&mut self, sym: SymId);

    fn global_set(&mut self, sym: SymId);

    /// A load or store at the address on the stack plus `offset`, naturally aligned.
    fn mem(&mut self, kind: Mem, offset: u64);

    /// A `simd128` instruction.
    fn simd(&mut self, op: Simd);

    /// A `v128` access at the address on the stack plus `offset`, naturally aligned; a store of a
    /// lane stores lane 0.
    fn simd_mem(&mut self, kind: SimdMem, offset: u64);

    /// `block`, with a result of `ty` or none.
    fn block(&mut self, ty: Option<WasmTy>);

    fn loop_(&mut self);
    fn if_(&mut self, ty: Option<WasmTy>);
    fn else_(&mut self);
    fn end(&mut self);
    fn br(&mut self, depth: u32);
    fn br_if(&mut self, depth: u32);
    fn br_table(&mut self, targets: &[u32], default: u32);
    fn call(&mut self, sym: SymId);

    /// `call_indirect` through the function table `table` (`__indirect_function_table`), the
    /// index on top of the stack. `type_sym` is a symbol whose signature is `ty`: the type
    /// index relocation names it.
    fn call_indirect(&mut self, ty: &FuncType, type_sym: SymId, table: SymId);

    /// The address of the data symbol `sym` plus `addend`, as a pointer constant.
    fn mem_addr(&mut self, sym: SymId, addend: i64);

    /// The table index of the function `sym`, as a pointer constant.
    fn func_addr(&mut self, sym: SymId);

    /// `memory.copy`: (dst, src, size).
    fn memory_copy(&mut self);

    /// `memory.fill`: (dst, byte, size).
    fn memory_fill(&mut self);

    /// `memory.size`: the memory's size in pages.
    fn memory_size(&mut self);

    /// `memory.grow`: (pages) -> the old size, or -1.
    fn memory_grow(&mut self);

    /// Ends the function; `locals` are the types of the locals after the parameters.
    fn finish(&mut self, locals: &[WasmTy]);

    /// Starts over, keeping the capacity.
    fn clear(&mut self);
}

/// Unsigned LEB128.
pub fn uleb(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let byte = (v & 0x7f) as u8;

        v >>= 7;

        if v == 0 {
            out.push(byte);
            return;
        }

        out.push(byte | 0x80);
    }
}

/// Signed LEB128.
pub fn sleb(out: &mut Vec<u8>, mut v: i64) {
    loop {
        let byte = (v & 0x7f) as u8;

        v >>= 7;

        let done = (v == 0 && byte & 0x40 == 0) || (v == -1 && byte & 0x40 != 0);

        if done {
            out.push(byte);
            return;
        }

        out.push(byte | 0x80);
    }
}

/// `v` as an unsigned LEB128 of exactly `width` bytes, the form a relocated field takes.
pub fn uleb_padded(out: &mut Vec<u8>, mut v: u64, width: usize) {
    for i in 0..width {
        let byte = (v & 0x7f) as u8;

        v >>= 7;
        out.push(if i + 1 < width {
            byte | 0x80
        } else {
            byte
        });
    }
}

/// `v` as a signed LEB128 of exactly `width` bytes.
pub fn sleb_padded(out: &mut Vec<u8>, mut v: i64, width: usize) {
    for i in 0..width {
        let byte = (v & 0x7f) as u8;

        v >>= 7;
        out.push(if i + 1 < width {
            byte | 0x80
        } else {
            byte & 0x7f
        });
    }
}

/// The low `n` bytes of `v`, least significant first: wasm is little-endian whatever the host.
fn put_le(out: &mut Vec<u8>, v: u64, n: u32) {
    for i in 0..n {
        out.push((v >> (8 * i)) as u8);
    }
}

fn f32_finite(bits: u32) -> bool {
    (bits >> 23) & 0xff != 0xff
}

fn f64_finite(bits: u64) -> bool {
    (bits >> 52) & 0x7ff != 0x7ff
}

/// Where a `local.set` is in the code.
#[derive(Clone, Copy)]
struct LastSet {
    local: u32,
    at: usize,
    end: usize,
}

/// The binary encoder.
pub struct Bin {
    wasm64: bool,
    code: Vec<u8>,
    /// The last `local.set` written, until a `local.get`.
    last_set: Option<LastSet>,
    code_relocs: Vec<CodeReloc>,
    body: Vec<u8>,
    body_relocs: Vec<CodeReloc>,
}

impl Bin {
    /// An encoder for a 32-bit (`wasm64` false) or 64-bit memory.
    pub fn new(wasm64: bool) -> Self {
        Bin {
            wasm64,
            code: Vec::new(),
            last_set: None,
            code_relocs: Vec::new(),
            body: Vec::new(),
            body_relocs: Vec::new(),
        }
    }

    /// The finished body: locals, code and `end`, without its size.
    pub fn bytes(&self) -> &[u8] {
        &self.body
    }

    /// Its symbol relocations, at offsets in [`Bin::bytes`].
    pub fn relocs(&self) -> &[CodeReloc] {
        &self.body_relocs
    }

    fn reloc(&mut self, kind: RelocKind, sym: SymId, addend: i64) {
        self.code_relocs.push(CodeReloc {
            at: self.code.len() as u32,
            kind,
            sym,
            addend,
        });
    }

    fn ptr_const(&mut self, kind: RelocKind, sym: SymId, addend: i64) {
        if self.wasm64 {
            self.code.push(0x42);
            self.reloc(kind, sym, addend);
            sleb_padded(&mut self.code, 0, 10);
        } else {
            self.code.push(0x41);
            self.reloc(kind, sym, addend);
            sleb_padded(&mut self.code, 0, 5);
        }
    }

    fn block_type(&mut self, ty: Option<WasmTy>) {
        self.code.push(ty.map_or(0x40, ty_code));
    }
}

impl Emit for Bin {
    fn pos(&self) -> u32 {
        self.code.len() as u32
    }

    fn body_start(&self) -> u32 {
        (self.body.len() - self.code.len() - 1) as u32
    }

    fn start(&mut self, _sym: SymId, _params: &[WasmTy], _results: &[WasmTy]) {
    }

    fn op(&mut self, op: Op) {
        let code = op.code();

        if code >= 0xfc00 {
            self.code.push(0xfc);
            uleb(&mut self.code, u64::from(code & 0xff));
        } else {
            self.code.push(code as u8);
        }
    }

    fn i32_const(&mut self, v: i32) {
        self.code.push(0x41);
        sleb(&mut self.code, i64::from(v));
    }

    fn i64_const(&mut self, v: i64) {
        self.code.push(0x42);
        sleb(&mut self.code, v);
    }

    fn f32_const(&mut self, bits: u32) {
        if f32_finite(bits) {
            self.code.push(0x43);
            put_le(&mut self.code, u64::from(bits), 4);
        } else {
            self.i32_const(bits as i32);
            self.op(Op::F32ReinterpretI32);
        }
    }

    fn f64_const(&mut self, bits: u64) {
        if f64_finite(bits) {
            self.code.push(0x44);
            put_le(&mut self.code, bits, 8);
        } else {
            self.i64_const(bits as i64);
            self.op(Op::F64ReinterpretI64);
        }
    }

    fn select(&mut self, _ty: WasmTy) {
        self.code.push(0x1b);
    }

    fn local_get(&mut self, i: u32) {
        // Right after `local.set` of the same local, one `local.tee` does both. Nothing
        // branches between two instructions: a label is an instruction of its own.
        if let Some(set) = self.last_set.take()
            && set.local == i
            && set.end == self.code.len()
        {
            self.code[set.at] = 0x22;

            return;
        }

        self.code.push(0x20);
        uleb(&mut self.code, u64::from(i));
    }

    fn local_set(&mut self, i: u32) {
        let at = self.code.len();

        self.code.push(0x21);
        uleb(&mut self.code, u64::from(i));
        self.last_set = Some(LastSet {
            local: i,
            at,
            end: self.code.len(),
        });
    }

    fn local_tee(&mut self, i: u32) {
        self.code.push(0x22);
        uleb(&mut self.code, u64::from(i));
    }

    fn global_get(&mut self, sym: SymId) {
        self.code.push(0x23);
        self.reloc(RelocKind::WasmGlobalIndexLeb, sym, 0);
        uleb_padded(&mut self.code, 0, 5);
    }

    fn global_set(&mut self, sym: SymId) {
        self.code.push(0x24);
        self.reloc(RelocKind::WasmGlobalIndexLeb, sym, 0);
        uleb_padded(&mut self.code, 0, 5);
    }

    fn mem(&mut self, kind: Mem, offset: u64) {
        self.code.push(kind.code());
        self.code.push(kind.align());
        uleb(&mut self.code, offset);
    }

    fn simd(&mut self, op: Simd) {
        self.code.push(0xfd);
        uleb(&mut self.code, u64::from(op.code()));
    }

    fn simd_mem(&mut self, kind: SimdMem, offset: u64) {
        let (code, align, _) = kind.parts();

        self.code.push(0xfd);
        uleb(&mut self.code, u64::from(code));
        self.code.push(align);
        uleb(&mut self.code, offset);

        if kind.has_lane() {
            self.code.push(0);
        }
    }

    fn block(&mut self, ty: Option<WasmTy>) {
        self.code.push(0x02);
        self.block_type(ty);
    }

    fn loop_(&mut self) {
        self.code.push(0x03);
        self.block_type(None);
    }

    fn if_(&mut self, ty: Option<WasmTy>) {
        self.code.push(0x04);
        self.block_type(ty);
    }

    fn else_(&mut self) {
        self.code.push(0x05);
    }

    fn end(&mut self) {
        self.code.push(0x0b);
    }

    fn br(&mut self, depth: u32) {
        self.code.push(0x0c);
        uleb(&mut self.code, u64::from(depth));
    }

    fn br_if(&mut self, depth: u32) {
        self.code.push(0x0d);
        uleb(&mut self.code, u64::from(depth));
    }

    fn br_table(&mut self, targets: &[u32], default: u32) {
        self.code.push(0x0e);
        uleb(&mut self.code, targets.len() as u64);

        for &t in targets {
            uleb(&mut self.code, u64::from(t));
        }

        uleb(&mut self.code, u64::from(default));
    }

    fn call(&mut self, sym: SymId) {
        self.code.push(0x10);
        self.reloc(RelocKind::WasmFuncIndexLeb, sym, 0);
        uleb_padded(&mut self.code, 0, 5);
    }

    fn call_indirect(&mut self, _ty: &FuncType, type_sym: SymId, table: SymId) {
        self.code.push(0x11);
        self.reloc(RelocKind::WasmTypeIndexLeb, type_sym, 0);
        uleb_padded(&mut self.code, 0, 5);
        self.reloc(RelocKind::WasmTableNumberLeb, table, 0);
        uleb_padded(&mut self.code, 0, 5);
    }

    fn mem_addr(&mut self, sym: SymId, addend: i64) {
        self.ptr_const(RelocKind::WasmMemAddrSleb, sym, addend);
    }

    fn func_addr(&mut self, sym: SymId) {
        self.ptr_const(RelocKind::WasmTableIndexSleb, sym, 0);
    }

    fn memory_copy(&mut self) {
        self.code.extend_from_slice(&[0xfc, 0x0a, 0x00, 0x00]);
    }

    fn memory_fill(&mut self) {
        self.code.extend_from_slice(&[0xfc, 0x0b, 0x00]);
    }

    fn memory_size(&mut self) {
        self.code.extend_from_slice(&[0x3f, 0x00]);
    }

    fn memory_grow(&mut self) {
        self.code.extend_from_slice(&[0x40, 0x00]);
    }

    fn finish(&mut self, locals: &[WasmTy]) {
        self.body.clear();
        self.body_relocs.clear();

        // Runs of one type, each `(count, type)`.
        let mut runs: Vec<(u32, WasmTy)> = Vec::new();

        for &ty in locals {
            match runs.last_mut() {
                Some((n, t)) if *t == ty => *n += 1,
                _ => runs.push((1, ty)),
            }
        }

        uleb(&mut self.body, runs.len() as u64);

        for (n, ty) in runs {
            uleb(&mut self.body, u64::from(n));
            self.body.push(ty_code(ty));
        }

        let base = self.body.len() as u32;

        self.body.extend_from_slice(&self.code);
        self.body.push(0x0b);
        self.body_relocs
            .extend(self.code_relocs.iter().map(|r| CodeReloc {
                at: r.at + base,
                ..*r
            }));
    }

    fn clear(&mut self) {
        self.code.clear();
        self.last_set = None;
        self.code_relocs.clear();
    }
}

/// Writes `bits` of an `f64` as a hexadecimal float literal (finite values only).
fn hex_f64(out: &mut String, bits: u64) {
    let sign = if bits >> 63 != 0 {
        "-"
    } else {
        ""
    };
    let exp = ((bits >> 52) & 0x7ff) as i32;
    let frac = bits & ((1 << 52) - 1);

    if exp == 0 && frac == 0 {
        let _ = write!(out, "{sign}0x0p0");
        return;
    }

    let (lead, e) = if exp == 0 {
        (0, -1022)
    } else {
        (1, exp - 1023)
    };
    let mut digits = format!("{frac:013x}");

    while digits.ends_with('0') {
        digits.pop();
    }

    if digits.is_empty() {
        let _ = write!(out, "{sign}0x{lead}p{e}");
    } else {
        let _ = write!(out, "{sign}0x{lead}.{digits}p{e}");
    }
}

/// The same for an `f32`.
fn hex_f32(out: &mut String, bits: u32) {
    let sign = if bits >> 31 != 0 {
        "-"
    } else {
        ""
    };
    let exp = ((bits >> 23) & 0xff) as i32;
    let frac = (bits & ((1 << 23) - 1)) << 1;

    if exp == 0 && frac == 0 {
        let _ = write!(out, "{sign}0x0p0");
        return;
    }

    let (lead, e) = if exp == 0 {
        (0, -126)
    } else {
        (1, exp - 127)
    };
    let mut digits = format!("{frac:06x}");

    while digits.ends_with('0') {
        digits.pop();
    }

    if digits.is_empty() {
        let _ = write!(out, "{sign}0x{lead}p{e}");
    } else {
        let _ = write!(out, "{sign}0x{lead}.{digits}p{e}");
    }
}

/// The text emitter: LLVM's wasm assembly, one function at a time.
pub struct Text<'a> {
    names: &'a dyn Fn(SymId, &mut String),
    wasm64: bool,
    name: String,
    header: String,
    code: String,
    out: String,
    /// The open constructs: `b`lock, `l`oop or `i`f, innermost last.
    open: Vec<u8>,
}

impl<'a> Text<'a> {
    /// An emitter that spells symbols through `names`.
    pub fn new(names: &'a dyn Fn(SymId, &mut String), wasm64: bool) -> Self {
        Text {
            names,
            wasm64,
            name: String::new(),
            header: String::new(),
            code: String::new(),
            out: String::new(),
            open: Vec::new(),
        }
    }

    /// The finished function: `.functype`, `.local`, the code and `end_function`.
    pub fn text(&self) -> &str {
        &self.out
    }

    fn line(&mut self, text: &str) {
        self.code.push('\t');
        self.code.push_str(text);
        self.code.push('\n');
    }

    fn line_with(&mut self, text: &str, arg: impl std::fmt::Display) {
        let _ = writeln!(self.code, "\t{text}\t{arg}");
    }

    fn sym(&self, sym: SymId) -> String {
        let mut s = String::new();

        (self.names)(sym, &mut s);
        s
    }

    fn block_line(&mut self, what: &str, ty: Option<WasmTy>) {
        match ty {
            Some(ty) => {
                let _ = writeln!(self.code, "\t{what}\t{}", ty_name(ty));
            }
            None => self.line(what),
        }
    }
}

/// `(a, b) -> (c)`.
pub fn signature_text(params: &[WasmTy], results: &[WasmTy]) -> String {
    let list = |tys: &[WasmTy]| {
        tys.iter()
            .map(|&t| ty_name(t))
            .collect::<Vec<_>>()
            .join(", ")
    };

    format!("({}) -> ({})", list(params), list(results))
}

impl Emit for Text<'_> {
    fn pos(&self) -> u32 {
        0
    }

    fn body_start(&self) -> u32 {
        0
    }

    fn start(&mut self, sym: SymId, params: &[WasmTy], results: &[WasmTy]) {
        self.name = self.sym(sym);
        self.header = format!(
            "\t.functype\t{} {}\n",
            self.name,
            signature_text(params, results)
        );
    }

    fn op(&mut self, op: Op) {
        self.line(op.name());
    }

    fn i32_const(&mut self, v: i32) {
        self.line_with("i32.const", v);
    }

    fn i64_const(&mut self, v: i64) {
        self.line_with("i64.const", v);
    }

    fn f32_const(&mut self, bits: u32) {
        if f32_finite(bits) {
            let mut s = String::new();

            hex_f32(&mut s, bits);
            self.line_with("f32.const", s);
        } else {
            self.i32_const(bits as i32);
            self.op(Op::F32ReinterpretI32);
        }
    }

    fn f64_const(&mut self, bits: u64) {
        if f64_finite(bits) {
            let mut s = String::new();

            hex_f64(&mut s, bits);
            self.line_with("f64.const", s);
        } else {
            self.i64_const(bits as i64);
            self.op(Op::F64ReinterpretI64);
        }
    }

    fn select(&mut self, ty: WasmTy) {
        // LLVM's assembler names the untyped `select` by its operands' type.
        let _ = writeln!(self.code, "\t{}.select", ty_name(ty));
    }

    fn local_get(&mut self, i: u32) {
        // As the binary encoder does.
        let set = format!("\tlocal.set\t{i}\n");

        if self.code.ends_with(&set) {
            self.code.truncate(self.code.len() - set.len());
            self.line_with("local.tee", i);
        } else {
            self.line_with("local.get", i);
        }
    }

    fn local_set(&mut self, i: u32) {
        self.line_with("local.set", i);
    }

    fn local_tee(&mut self, i: u32) {
        self.line_with("local.tee", i);
    }

    fn global_get(&mut self, sym: SymId) {
        let name = self.sym(sym);

        self.line_with("global.get", name);
    }

    fn global_set(&mut self, sym: SymId) {
        let name = self.sym(sym);

        self.line_with("global.set", name);
    }

    fn mem(&mut self, kind: Mem, offset: u64) {
        self.line_with(kind.name(), offset);
    }

    fn simd(&mut self, op: Simd) {
        self.line(op.name());
    }

    fn simd_mem(&mut self, kind: SimdMem, offset: u64) {
        let (_, _, name) = kind.parts();

        if kind.has_lane() {
            self.line_with(name, format_args!("{offset}, 0"));
        } else {
            self.line_with(name, offset);
        }
    }

    fn block(&mut self, ty: Option<WasmTy>) {
        self.open.push(b'b');
        self.block_line("block", ty);
    }

    fn loop_(&mut self) {
        self.open.push(b'l');
        self.line("loop");
    }

    fn if_(&mut self, ty: Option<WasmTy>) {
        self.open.push(b'i');
        self.block_line("if", ty);
    }

    fn else_(&mut self) {
        self.line("else");
    }

    fn end(&mut self) {
        // The assembler wants each construct closed by its own name.
        let what = match self.open.pop() {
            Some(b'l') => "end_loop",
            Some(b'i') => "end_if",
            _ => "end_block",
        };

        self.line(what);
    }

    fn br(&mut self, depth: u32) {
        self.line_with("br", depth);
    }

    fn br_if(&mut self, depth: u32) {
        self.line_with("br_if", depth);
    }

    fn br_table(&mut self, targets: &[u32], default: u32) {
        let mut s = String::from("{");

        for t in targets {
            let _ = write!(s, "{t}, ");
        }

        let _ = write!(s, "{default}}}");

        self.line_with("br_table", s);
    }

    fn call(&mut self, sym: SymId) {
        let name = self.sym(sym);

        self.line_with("call", name);
    }

    fn call_indirect(&mut self, ty: &FuncType, _type_sym: SymId, _table: SymId) {
        let sig = signature_text(&ty.params, &ty.results);

        self.line_with("call_indirect", format!("__indirect_function_table, {sig}"));
    }

    fn mem_addr(&mut self, sym: SymId, addend: i64) {
        let name = self.sym(sym);
        let op = if self.wasm64 {
            "i64.const"
        } else {
            "i32.const"
        };

        if addend == 0 {
            self.line_with(op, name);
        } else {
            self.line_with(op, format!("{name}{addend:+}"));
        }
    }

    fn func_addr(&mut self, sym: SymId) {
        self.mem_addr(sym, 0);
    }

    fn memory_copy(&mut self) {
        self.line_with("memory.copy", "0, 0");
    }

    fn memory_fill(&mut self) {
        self.line_with("memory.fill", 0);
    }

    fn memory_size(&mut self) {
        self.line_with("memory.size", 0);
    }

    fn memory_grow(&mut self) {
        self.line_with("memory.grow", 0);
    }

    fn finish(&mut self, locals: &[WasmTy]) {
        self.out.clear();
        self.out.push_str(&self.header);

        if !locals.is_empty() {
            let list = locals
                .iter()
                .map(|&t| ty_name(t))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(self.out, "\t.local\t{list}");
        }

        self.out.push_str(&self.code);
        self.out.push_str("\tend_function\n");
    }

    fn clear(&mut self) {
        self.code.clear();
        self.header.clear();
        self.open.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leb128_matches_the_specification_examples() {
        let mut out = Vec::new();

        uleb(&mut out, 624_485);
        assert_eq!(out, [0xe5, 0x8e, 0x26]);
        out.clear();
        sleb(&mut out, -123_456);
        assert_eq!(out, [0xc0, 0xbb, 0x78]);
        out.clear();
        sleb(&mut out, 64);
        assert_eq!(out, [0xc0, 0x00]);
        out.clear();
        sleb_padded(&mut out, -1, 5);
        assert_eq!(out, [0xff, 0xff, 0xff, 0xff, 0x7f]);
        out.clear();
        uleb_padded(&mut out, 1, 5);
        assert_eq!(out, [0x81, 0x80, 0x80, 0x80, 0x00]);
    }

    #[test]
    fn hex_floats_spell_the_exact_value() {
        let f = |v: f64| {
            let mut s = String::new();

            hex_f64(&mut s, v.to_bits());
            s
        };
        let g = |v: f32| {
            let mut s = String::new();

            hex_f32(&mut s, v.to_bits());
            s
        };

        assert_eq!(f(3.0), "0x1.8p1");
        assert_eq!(f(-0.0), "-0x0p0");
        assert_eq!(f(1.0), "0x1p0");
        assert_eq!(f(f64::from_bits(1)), "0x0.0000000000001p-1022");
        assert_eq!(g(1.5), "0x1.8p0");
        assert_eq!(g(f32::from_bits(1)), "0x0.000002p-126");
    }
}
