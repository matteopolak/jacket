// The flat IR that jaic's `jaic-tpde` crate hands TPDE (`-backend tpde`): one module per
// codegen unit, laid out in arrays. The Rust side has done every semantic expansion (implicit
// width changes, runtime checks, memory results, intrinsics as calls), so each instruction here
// maps to one TPDE encoder or a short sequence (docs/maintainers/native/tpde-backend.md).
//
// Values are numbered across the module; each function's are a contiguous run starting with its
// parameters, and instructions refer to them by module index. A constant is
// a value with JT_CONST and its bits; a stack slot is a value with JT_SLOT, its size in `bits` and
// its alignment in `align`, and stands for the slot's address. Neither is defined by an
// instruction. Integers narrower than 32 bits keep undefined upper bits in registers; whoever
// needs them extended extends them.
#pragma once

#include <stddef.h>
#include <stdint.h>

#include "sections.h"

#ifdef __cplusplus
extern "C" {
#endif

enum JtTy { JT_I8, JT_I16, JT_I32, JT_I64, JT_F32, JT_F64 };

enum JtValKind { JT_VALUE, JT_CONST, JT_SLOT };

enum JtOp {
  JT_BIN,          // ops [a, b], res [dst]; sub: JtBin
  JT_UN,           // ops [a], res [dst]; sub: JtUn
  JT_CMP,          // ops [a, b], res [dst: I8 0/1]; ty: operand type; sub: JtCmp
  JT_SELECT,       // ops [cond (0/1), a, b], res [dst]
  JT_CONV,         // ops [src], res [dst]; ty: to, flags: from; sub: JtConv
  JT_LOAD,         // ops [addr], res [dst]
  JT_STORE,        // ops [addr, value]
  JT_SYM,          // res [dst]: the address of symbol `aux`
  JT_CALL,         // ops [args..., x87 result address, callee if indirect], res [results...];
                   // aux: symbol, aux2: the first JtArgAttr of the arguments or UINT32_MAX
  JT_OVERFLOW,     // ops [a, b], res [value, flag: I8 0/1]; ty: operand type; sub: JtOverflow
  // Atomics: ty is the integer class of the memory, addr is aligned to it.
  JT_ATOMIC_LOAD,  // ops [addr], res [dst]
  JT_ATOMIC_STORE, // ops [addr, value]; sub: 1 when sequentially consistent
  JT_ATOMIC_RMW,   // ops [addr, value], res [previous]; sub: JtAtomic
  JT_CMPXCHG,      // ops [addr, expected, new], res [previous, swapped: I8 0/1]
  // Checks: ops as below, aux: the source file's name (a C string symbol) or UINT32_MAX.
  JT_CHECK_NULL,   // ops [addr]: report a null access (imm: kind | line << 8) below 4096
  JT_CHECK_ZERO,   // ops [x]: report division by zero when x is 0 (imm: line)
  JT_CHECK_BOUNDS, // ops [index, count]: report when index >= count, unsigned (imm: line)
  JT_DEBUGTRAP,    // int3
  JT_LOC,          // imm: the caller's location index, reported back in JtLine (debug information only)
  // Terminators: the last instruction of each block.
  JT_BR,     // aux: block
  JT_CONDBR, // ops [cond], ty: cond type; aux: then block, aux2: else block
  JT_SWITCH, // ops [value]; aux: first case, aux2: case count, imm: default block
  JT_RET,    // ops [results...], or with JT_RET_X87 [the address of the x87 result]
  JT_TRAP,   // ud2; also a terminator
};

enum JtBin {
  JT_ADD, JT_SUB, JT_MUL, JT_UDIV, JT_SDIV, JT_UREM, JT_SREM, JT_AND, JT_OR, JT_XOR,
  JT_SHL, JT_LSHR, JT_ASHR, JT_ROTL, JT_ROTR, JT_FADD, JT_FSUB, JT_FMUL, JT_FDIV,
};

enum JtUn { JT_NEG, JT_NOT, JT_FNEG, JT_SQRT, JT_FABS, JT_POPCNT, JT_CTLZ, JT_CTTZ, JT_BSWAP };

// FEQ is ordered and equal, FNE unordered or unequal, the other float comparisons ordered.
enum JtCmp {
  JT_EQ, JT_NE, JT_SLT, JT_SLE, JT_SGT, JT_SGE, JT_ULT, JT_ULE, JT_UGT, JT_UGE,
  JT_FEQ, JT_FNE, JT_FLT, JT_FLE, JT_FGT, JT_FGE,
};

// Float to integer conversions saturate and produce 32 or 64 bits.
enum JtConv { JT_TRUNC, JT_ZEXT, JT_SEXT, JT_FTOS, JT_FTOU, JT_STOF, JT_UTOF, JT_FEXT, JT_FTRUNC, JT_BITCAST };

enum JtOverflow { JT_SADD, JT_UADD, JT_SSUB, JT_USUB, JT_SMUL, JT_UMUL };

// The operation of a JT_ATOMIC_RMW: the memory becomes `op(memory, value)`.
enum JtAtomic { JT_ATOMIC_XCHG, JT_ATOMIC_ADD, JT_ATOMIC_SUB, JT_ATOMIC_AND, JT_ATOMIC_OR, JT_ATOMIC_XOR };

// JT_CALL_X87: the callee returns an x87 `long double` in st(0), stored to the operand after the
// arguments.
enum JtCallFlags { JT_CALL_VARARG = 1, JT_CALL_INDIRECT = 2, JT_CALL_X87 = 4 };

// JT_RET_X87: return the x87 `long double` at the operand in st(0).
enum JtRetFlags { JT_RET_X87 = 1 };

enum JtSymFlags {
  JT_SYM_DATA = 1,    // data rather than a function
  JT_SYM_DEFINED = 2, // defined in this module (by a JtFunc or a JtData)
  JT_SYM_GLOBAL = 4,  // global binding; otherwise local (an undefined symbol always binds globally)
  JT_SYM_HIDDEN = 8,  // hidden visibility: defined in the same linked image, reached directly
};

typedef struct JtVal {
  uint64_t bits; // JT_CONST: the bits; JT_SLOT: the size
  uint32_t align; // JT_SLOT
  uint8_t ty, kind, pad[2];
} JtVal;

typedef struct JtInst {
  uint64_t imm;
  uint32_t refs; // index into JtModule::refs: the operands, then the results
  uint32_t aux, aux2;
  uint16_t nops;
  uint8_t nres, op, sub, ty, flags, pad;
} JtInst;

typedef struct JtCase {
  uint64_t value;
  uint32_t block, pad;
} JtCase;

typedef struct JtBlock {
  uint32_t first_inst, ninsts, first_succ, nsuccs;
} JtBlock;

// How an argument or parameter travels: with a nonzero size, it is the address of a C aggregate
// copied to the argument area (`byval`); otherwise as its value.
typedef struct JtArgAttr {
  uint32_t size, align;
} JtArgAttr;

typedef struct JtFunc {
  uint32_t sym;
  uint32_t first_block, nblocks; // blocks are numbered across the module
  uint32_t first_val, nvals, nparams;
  uint32_t first_param_attr; // the first JtArgAttr of the parameters, or UINT32_MAX
  uint8_t has_calls, pad[3];
} JtFunc;

typedef struct JtSym {
  const char *name;
  uint32_t len;
  uint32_t flags; // JtSymFlags
} JtSym;

typedef struct JtReloc {
  uint64_t offset;
  int64_t addend;
  uint32_t sym, pad;
} JtReloc;

// A data object, or with `code` a function given as machine code (no relocations).
typedef struct JtData {
  const uint8_t *bytes; // NULL: all zero
  uint64_t size;
  uint32_t sym, align, first_reloc, nrelocs;
  uint8_t read_only, code, pad[6];
} JtData;

typedef struct JtModule {
  const JtSym *syms;
  const JtFunc *funcs;
  const JtBlock *blocks;
  const uint32_t *succs;
  const JtInst *insts;
  const uint32_t *refs;
  const JtVal *vals;
  const JtCase *cases;
  const JtData *data;
  const JtReloc *relocs;
  const JtArgAttr *arg_attrs;
  uint32_t nsyms, nfuncs, ndata;
  // What a failed check calls: `program.check_failed(reason, a, b, fatal, line, file)`, or
  // UINT32_MAX for none; `jaic.null_fail(desc, address, file)`. Symbols.
  uint32_t check_handler, null_fail;
  uint32_t reason_divide_by_zero, reason_bounds;
} JtModule;

// A function's place in the object's text section.
typedef struct JtFuncRange {
  uint64_t offset, size;
} JtFuncRange;

// A JT_LOC's place: the offset in the text section, the function, and the instruction's location
// index.
typedef struct JtLine {
  uint64_t offset;
  uint32_t func, loc;
} JtLine;

typedef struct JtCompiler JtCompiler;

// Compile `module` for x86-64 ELF. On failure returns NULL and sets `*error` to a message to
// release with jt_free.
JtCompiler *jt_compile_x64(const JtModule *module, char **error);
// Where each function landed, in module order.
const JtFuncRange *jt_func_ranges(const JtCompiler *c, size_t *count);
const JtLine *jt_lines(const JtCompiler *c, size_t *count);
// Add `count` debug sections to the object, before jt_finish; their symbol targets are module
// symbols. Returns 0, or 1 with `*error` set to a message to release with jt_free.
int jt_add_debug(JtCompiler *c, const JtDebugSection *sections, size_t count, char **error);
// The object file; releases the compiler. Release the bytes with jt_free.
uint8_t *jt_finish(JtCompiler *c, size_t *size);
void jt_discard(JtCompiler *c);
void jt_free(void *p);

#ifdef __cplusplus
}
#endif
