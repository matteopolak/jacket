// The x86-64 instruction compiler for the flat jaic IR (jai_tpde.h), on TPDE's framework and the
// instruction encoders tpde-encodegen derives for TPDE-LLVM (encode_template_x64.hpp), which do
// not depend on LLVM. Each instruction is one encoder call or a short sequence; the Rust side has
// already spelled out jaic's semantics (docs/native/tpde-direct.md).
//
// A runtime check is a compare and a jump to a stub after the function's body: the stub calls
// the reporting procedure with the checked registers and traps, so the check splits no block.

#include <algorithm>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <optional>
#include <string>
#include <unordered_set>
#include <vector>

#include "../capture.hpp"
#include "JaiAdaptor.hpp"
#include "encode_template_x64.hpp"
#include "tpde/ELF.hpp"
#include "tpde/x64/CompilerX64.hpp"

namespace jaic_tpde {
namespace {

using namespace tpde;
using Config = x64::PlatformConfig;

constexpr u32 NONE = ~0u;

u32 ty_bits(u8 ty) {
  switch (ty) {
  case JT_I8: return 8;
  case JT_I16: return 16;
  case JT_I32: return 32;
  case JT_F32: return 32;
  default: return 64;
  }
}

bool ty_float(u8 ty) { return ty == JT_F32 || ty == JT_F64; }

struct JaiCompilerX64 : x64::CompilerX64<JaiAdaptor, JaiCompilerX64, CompilerBase, Config>,
                        tpde_encodegen::EncodeCompiler<JaiAdaptor, JaiCompilerX64, CompilerBase, Config> {
  using Base = x64::CompilerX64<JaiAdaptor, JaiCompilerX64, CompilerBase, Config>;
  using Encode = tpde_encodegen::EncodeCompiler<JaiAdaptor, JaiCompilerX64, CompilerBase, Config>;

  using ScratchReg = typename Base::ScratchReg;
  using ValuePartRef = typename Base::ValuePartRef;
  using ValuePart = typename Base::ValuePart;
  using ValueRef = typename Base::ValueRef;
  using GenericValuePart = typename Base::GenericValuePart;
  using AsmReg = typename Base::AsmReg;
  using CallArg = typename Base::CallArg;
  using CallBuilder = typename Base::CallBuilder;
  using RetBuilder = typename Base::RetBuilder;
  using InstRange = typename Base::InstRange;
  using Jump = typename Base::Jump;

  using Bin = bool (Encode::*)(GenericValuePart &&, GenericValuePart &&, ValuePart &);
  using Un = bool (Encode::*)(GenericValuePart &&, ValuePart &);

  // An overloaded encoder needs a target type to name one overload, which `?:` doesn't give.
  static Bin pick(bool first, Bin a, Bin b) { return first ? a : b; }

  struct ValRefSpecial {
    uint8_t mode = 4;
    uint8_t ty;
    u64 bits;
  };

  enum class StubKind : u8 { Null, Zero, Bounds };

  struct Stub {
    Label label;
    StubKind kind;
    AsmReg a, b;
    u64 imm;
    u32 file;
  };

  struct PendingLine {
    Label label;
    u32 loc;
  };

  const JtModule *m;
  std::unique_ptr<JaiAdaptor> owned;
  std::vector<SymRef> syms;
  std::vector<Stub> stubs;
  std::vector<PendingLine> pending;
  std::vector<JtFuncRange> ranges;
  std::vector<JtLine> lines;

  explicit JaiCompilerX64(std::unique_ptr<JaiAdaptor> adaptor)
      : Base{adaptor.get()}, m(adaptor->m), owned(std::move(adaptor)) {
    static_assert(tpde::Compiler<JaiCompilerX64, Config>);
    syms.resize(m->nsyms);
    ranges.resize(m->nfuncs);
  }

  void reset() {
    Base::reset();
    Encode::reset();
  }

  static IRValueRef V(u32 v) { return IRValueRef(v); }

  // ---- What the framework asks of a compiler.

  bool cur_func_may_emit_calls() const { return owned->cur->has_calls; }

  SymRef cur_personality_func() const { return {}; }

  struct ValueParts {
    u8 ty;
    static u32 count() { return 1; }
    u32 size_bytes(u32) const { return ty_bits(ty) / 8; }
    RegBank reg_bank(u32) const { return ty_float(ty) ? Config::FP_BANK : Config::GP_BANK; }
  };

  ValueParts val_parts(IRValueRef v) const { return ValueParts{m->vals[u32(v)].ty}; }

  std::optional<ValRefSpecial> val_ref_special(IRValueRef v) const {
    const JtVal &val = m->vals[u32(v)];
    if (val.kind != JT_CONST) {
      return std::nullopt;
    }
    return ValRefSpecial{.ty = val.ty, .bits = val.bits};
  }

  ValuePart val_part_ref_special(ValRefSpecial &special, u32) {
    ValueParts parts{special.ty};
    return ValuePart(special.bits, parts.size_bytes(0), parts.reg_bank(0));
  }

  void define_func_idx(IRFuncRef func, u32 idx) { syms[m->funcs[u32(func)].sym] = this->func_syms[idx]; }

  bool hook_post_func_sym_init();

  void finish_func(u32 func_idx);
  // Add debug sections after compilation; false with `error` set when a relocation is invalid.
  bool add_debug(const JtDebugSection *sections, size_t count, std::string &error);

  bool compile_inst(IRInstRef, InstRange);

  // ---- Helpers.

  GenericValuePart konst(u64 bits, u8 ty) {
    ValueParts parts{ty};
    return ValuePart(bits, parts.size_bytes(0), parts.reg_bank(0));
  }

  // `part` widened to 32 bits when narrower, for encoders that read all 32.
  ValuePartRef widen(ValuePartRef &&part, u8 ty, bool sign) {
    if (ty_bits(ty) < 32) {
      return std::move(part).into_extended(sign, ty_bits(ty), 32);
    }
    return std::move(part);
  }

  void sym_address(AsmReg dst, u32 sym) {
    // A symbol this module leaves undefined binds globally whatever its flags, so only a hidden
    // one or one defined here as local is known to resolve inside the executable.
    const JtSym &s = m->syms[sym];
    const bool local = (s.flags & JT_SYM_DEFINED) && !(s.flags & JT_SYM_GLOBAL);
    if ((s.flags & JT_SYM_HIDDEN) || local) {
      ASM(LEA64rm, dst, FE_MEM(FE_IP, 0, FE_NOREG, -1));
      this->reloc_text(syms[sym], elf::R_X86_64_PC32, this->text_writer.offset() - 4, -4);
    } else {
      ASM(MOV64rm, dst, FE_MEM(FE_IP, 0, FE_NOREG, -1));
      this->reloc_text(syms[sym], elf::R_X86_64_GOTPCREL, this->text_writer.offset() - 4, -4);
    }
  }

  void call_sym(u32 sym) {
    this->text_writer.ensure_space(16);
    ASM(CALL, this->text_writer.cur_ptr() + 5);
    this->reloc_text(syms[sym], elf::R_X86_64_PLT32, this->text_writer.offset() - 4, -4);
  }

  // An address operand: a stack slot folds into the memory operand.
  GenericValuePart address(ValuePartRef &part) {
    if (part.has_assignment() && part.assignment().is_stack_variable()) {
      return typename GenericValuePart::Expr{AsmReg::BP, part.assignment().variable_stack_off()};
    }
    return std::move(part);
  }

  bool compile_bin(const JtInst &, const u32 *ops, const u32 *res);
  bool compile_un(const JtInst &, const u32 *ops, const u32 *res);
  bool compile_cmp(const JtInst &, const u32 *ops, const u32 *res);
  bool compile_conv(const JtInst &, const u32 *ops, const u32 *res);
  bool compile_load(const JtInst &, const u32 *ops, const u32 *res);
  bool compile_store(const JtInst &, const u32 *ops);
  bool compile_call(const JtInst &, const u32 *ops, const u32 *res);
  bool compile_overflow(const JtInst &, const u32 *ops, const u32 *res);
  bool compile_atomic(const JtInst &, const u32 *ops, const u32 *res);
  bool compile_check(const JtInst &, const u32 *ops);
  void emit_stub(const Stub &);
};

bool JaiCompilerX64::hook_post_func_sym_init() {
  using Binding = Assembler::SymBinding;
  std::unordered_set<u32> code_syms;
  for (u32 i = 0; i < m->ndata; ++i) {
    if (m->data[i].code) {
      code_syms.insert(m->data[i].sym);
    }
  }
  for (u32 i = 0; i < m->nsyms; ++i) {
    const JtSym &s = m->syms[i];
    std::string_view name{s.name, s.len};
    if (!syms[i].valid()) {
      if (!(s.flags & JT_SYM_DEFINED)) {
        syms[i] = this->assembler.sym_add_undef(name, Binding::GLOBAL);
      } else if (code_syms.contains(i)) {
        syms[i] = this->assembler.sym_predef_func(name, (s.flags & JT_SYM_GLOBAL) ? Binding::GLOBAL : Binding::LOCAL);
      } else if (s.flags & JT_SYM_DATA) {
        syms[i] = this->assembler.sym_predef_data(name, (s.flags & JT_SYM_GLOBAL) ? Binding::GLOBAL : Binding::LOCAL);
      } else {
        TPDE_LOG_ERR("function {} is marked defined but has no body", name);
        return false;
      }
    }
    if (s.flags & JT_SYM_HIDDEN) {
      this->assembler.sym_set_visibility(syms[i], elf::AssemblerElf::SymVisibility::HIDDEN);
    }
  }

  for (u32 i = 0; i < m->ndata; ++i) {
    const JtData &d = m->data[i];
    u32 align = std::max(d.align, 1u);
    if (d.code) {
      if (!d.bytes || d.nrelocs) {
        TPDE_LOG_ERR("machine code must be given as bytes, without relocations");
        return false;
      }
      this->text_writer.begin_func(std::max(align, 16u), u32(d.size));
      u64 start = this->text_writer.offset();
      this->text_writer.ensure_space(d.size);
      std::memcpy(this->text_writer.cur_ptr(), d.bytes, d.size);
      this->text_writer.cur_ptr() += d.size;
      this->assembler.sym_def(syms[d.sym], this->text_writer.get_sec_ref(), start, d.size);
      this->text_writer.finish_func();
      continue;
    }
    if (!d.bytes && d.nrelocs == 0) {
      SectionKind kind = d.read_only ? SectionKind::ReadOnly : SectionKind::BSS;
      this->assembler.sym_def_predef_zero(this->assembler.get_default_section(kind), syms[d.sym], u32(d.size), align);
      continue;
    }
    SectionKind kind = d.nrelocs ? (d.read_only ? SectionKind::DataRelRO : SectionKind::Data)
                                 : (d.read_only ? SectionKind::ReadOnly : SectionKind::Data);
    SecRef sec = this->assembler.get_default_section(kind);
    u32 off = 0;
    if (d.bytes) {
      this->assembler.sym_def_predef_data(sec, syms[d.sym], std::span(d.bytes, d.size), align, &off);
    } else {
      std::vector<u8> zeros(d.size);
      this->assembler.sym_def_predef_data(sec, syms[d.sym], std::span<const u8>(zeros), align, &off);
    }
    for (u32 r = d.first_reloc; r < d.first_reloc + d.nrelocs; ++r) {
      const JtReloc &rel = m->relocs[r];
      this->assembler.reloc_abs(sec, syms[rel.sym], off + rel.offset, rel.addend);
    }
  }
  return true;
}

void JaiCompilerX64::emit_stub(const Stub &s) {
  this->label_place(s.label);
  if (s.kind == StubKind::Null) {
    ASM(PUSHr, s.a);
    ASM(POPr, FE_SI);
    ASM(MOV64ri, FE_DI, s.imm);
    if (s.file != NONE) {
      sym_address(AsmReg::DX, s.file);
    } else {
      ASM(XOR32rr, FE_DX, FE_DX);
    }
    ASM(AND64ri, FE_SP, -16);
    call_sym(m->null_fail);
    ASM(UD2);
    return;
  }

  if (m->check_handler != NONE) {
    // report(reason, a, b, fatal, line, file); the pushes move a and b without clobbering
    // either on the way.
    if (s.kind == StubKind::Bounds) {
      ASM(PUSHr, s.a);
      ASM(PUSHr, s.b);
      ASM(POPr, FE_DX);
      ASM(POPr, FE_SI);
      ASM(MOV32ri, FE_DI, m->reason_bounds);
    } else {
      ASM(XOR32rr, FE_SI, FE_SI);
      ASM(XOR32rr, FE_DX, FE_DX);
      ASM(MOV32ri, FE_DI, m->reason_divide_by_zero);
    }
    ASM(MOV32ri, FE_CX, 1);
    ASM(MOV64ri, FE_R8, s.imm);
    if (s.file != NONE) {
      sym_address(AsmReg::R9, s.file);
    } else {
      ASM(XOR32rr, FE_R9, FE_R9);
    }
    ASM(AND64ri, FE_SP, -16);
    call_sym(m->check_handler);
  }
  ASM(UD2);
}

void JaiCompilerX64::finish_func(u32 func_idx) {
  for (const Stub &s : stubs) {
    emit_stub(s);
  }
  stubs.clear();
  Base::finish_func(func_idx);

  // The prologue was shortened in place; labels know by how much.
  ranges[func_idx] = {this->func_start_off, this->text_writer.offset() - this->func_start_off};
  for (const PendingLine &p : pending) {
    lines.push_back({this->text_writer.label_offset(p.label), func_idx, p.loc});
  }
  pending.clear();
}

bool JaiCompilerX64::add_debug(const JtDebugSection *sections, size_t count, std::string &error) {
  // Every section is named before any section symbol exists: ELF section symbols are made once.
  std::vector<SecRef> refs;
  for (size_t i = 0; i < count; ++i) {
    const tpde::Assembler::TargetInfo::SectionFlags flags{.type = elf::SHT_PROGBITS, .flags = 0, .name = 0};
    SecRef ref = this->assembler.create_section(flags);
    this->assembler.rename_section(ref, std::string_view(sections[i].name, sections[i].name_len));
    refs.push_back(ref);
  }
  for (size_t i = 0; i < count; ++i) {
    const JtDebugSection &sec = sections[i];
    auto &data = this->assembler.get_section(refs[i]).data;
    data.append(sec.bytes, sec.bytes + sec.size);
    for (u32 r = 0; r < sec.nrelocs; ++r) {
      const JtDebugReloc &rel = sec.relocs[r];
      // `m` is gone by now (it lived for the compile only); `syms` is the compiler's own.
      if ((rel.size != 4 && rel.size != 8) || rel.offset + rel.size > sec.size ||
          rel.target >= (rel.to_section ? count : syms.size())) {
        error = "invalid relocation in debug section " + std::string(sec.name, sec.name_len);
        return false;
      }
      SymRef sym = rel.to_section ? this->assembler.section_symbol(refs[rel.target]) : syms[rel.target];
      u32 type = rel.size == 4 ? elf::R_X86_64_32 : elf::R_X86_64_64;
      this->assembler.reloc_sec(refs[i], sym, type, u32(rel.offset), rel.addend);
    }
  }
  return true;
}

bool JaiCompilerX64::compile_inst(IRInstRef ref, InstRange) {
  const JtInst &in = m->insts[u32(ref)];
  const u32 *ops = m->refs + in.refs;
  const u32 *res = ops + in.nops;

  switch (in.op) {
  case JT_BIN: return compile_bin(in, ops, res);
  case JT_UN: return compile_un(in, ops, res);
  case JT_CMP: return compile_cmp(in, ops, res);
  case JT_SELECT: {
    ValueRef c = this->val_ref(V(ops[0]));
    ValueRef a = this->val_ref(V(ops[1]));
    ValueRef b = this->val_ref(V(ops[2]));
    ValueRef r = this->result_ref(V(res[0]));
    switch (in.ty) {
    case JT_F32: return encode_select_f32(c.part(0), a.part(0), b.part(0), r.part(0));
    case JT_F64: return encode_select_f64(c.part(0), a.part(0), b.part(0), r.part(0));
    case JT_I64: return encode_select_i64(c.part(0), a.part(0), b.part(0), r.part(0));
    default: return encode_select_i32(c.part(0), a.part(0), b.part(0), r.part(0));
    }
  }
  case JT_CONV: return compile_conv(in, ops, res);
  case JT_LOAD: return compile_load(in, ops, res);
  case JT_STORE: return compile_store(in, ops);
  case JT_SYM: {
    auto [rv, rp] = this->result_ref_single(V(res[0]));
    sym_address(rp.alloc_reg(), in.aux);
    rp.set_modified();
    return true;
  }
  case JT_CALL: return compile_call(in, ops, res);
  case JT_OVERFLOW: return compile_overflow(in, ops, res);
  case JT_ATOMIC_LOAD:
  case JT_ATOMIC_STORE:
  case JT_ATOMIC_RMW:
  case JT_CMPXCHG: return compile_atomic(in, ops, res);
  case JT_CHECK_NULL:
  case JT_CHECK_ZERO:
  case JT_CHECK_BOUNDS: return compile_check(in, ops);
  case JT_DEBUGTRAP: return encode_debugtrap();
  case JT_LOC: {
    Label label = this->text_writer.label_create();
    this->label_place(label);
    pending.push_back({label, u32(in.imm)});
    return true;
  }
  case JT_BR: this->generate_uncond_branch(IRBlockRef(in.aux)); return true;
  case JT_CONDBR: {
    auto [cv, cp] = this->val_ref_single(V(ops[0]));
    AsmReg reg = cp.load_to_reg();
    switch (in.ty) {
    case JT_I8: ASM(TEST8rr, reg, reg); break;
    case JT_I16: ASM(TEST16rr, reg, reg); break;
    case JT_I32: ASM(TEST32rr, reg, reg); break;
    default: ASM(TEST64rr, reg, reg); break;
    }
    this->generate_cond_branch(Jump::jne, IRBlockRef(in.aux), IRBlockRef(in.aux2));
    return true;
  }
  case JT_SWITCH: {
    util::SmallVector<std::pair<u64, IRBlockRef>, 64> cases;
    for (u32 i = in.aux; i < in.aux + in.aux2; ++i) {
      cases.push_back({m->cases[i].value, IRBlockRef(m->cases[i].block)});
    }
    ScratchReg cond = this->val_ref(V(ops[0])).part(0).into_scratch();
    this->generate_switch(std::move(cond), ty_bits(in.ty), IRBlockRef(u32(in.imm)), cases);
    return true;
  }
  case JT_RET: {
    if (in.flags & JT_RET_X87) {
      auto [av, ap] = this->val_ref_single(V(ops[0]));
      ASM(FLDm80, FE_MEM(ap.load_to_reg(), 0, FE_NOREG, 0));
      RetBuilder rb{*this, *this->cur_cc_assigner()};
      rb.ret();
      return !rb.has_error();
    }
    RetBuilder rb{*this, *this->cur_cc_assigner()};
    for (u32 i = 0; i < in.nops; ++i) {
      rb.add(V(ops[i]));
    }
    rb.ret();
    return !rb.has_error();
  }
  case JT_TRAP:
    encode_trap();
    this->release_regs_after_return();
    return true;
  default: TPDE_LOG_ERR("tpde-direct: unknown instruction {}", in.op); return false;
  }
}

bool JaiCompilerX64::compile_bin(const JtInst &in, const u32 *ops, const u32 *res) {
  ValueRef a = this->val_ref(V(ops[0]));
  ValueRef b = this->val_ref(V(ops[1]));
  ValueRef r = this->result_ref(V(res[0]));
  ValuePartRef pa = a.part(0), pb = b.part(0);
  ValuePartRef pr = r.part(0);
  bool w64 = in.ty == JT_I64 || in.ty == JT_F64;
  Bin fn = nullptr;

  switch (in.sub) {
  case JT_FADD: fn = pick(w64, &JaiCompilerX64::encode_addf64, &JaiCompilerX64::encode_addf32); break;
  case JT_FSUB: fn = pick(w64, &JaiCompilerX64::encode_subf64, &JaiCompilerX64::encode_subf32); break;
  case JT_FMUL: fn = pick(w64, &JaiCompilerX64::encode_mulf64, &JaiCompilerX64::encode_mulf32); break;
  case JT_FDIV: fn = pick(w64, &JaiCompilerX64::encode_divf64, &JaiCompilerX64::encode_divf32); break;
  case JT_ADD: fn = pick(w64, &JaiCompilerX64::encode_addi64, &JaiCompilerX64::encode_addi32); break;
  case JT_SUB: fn = pick(w64, &JaiCompilerX64::encode_subi64, &JaiCompilerX64::encode_subi32); break;
  case JT_MUL: fn = pick(w64, &JaiCompilerX64::encode_muli64, &JaiCompilerX64::encode_muli32); break;
  case JT_AND: fn = pick(w64, &JaiCompilerX64::encode_landi64, &JaiCompilerX64::encode_landi32); break;
  case JT_OR: fn = pick(w64, &JaiCompilerX64::encode_lori64, &JaiCompilerX64::encode_lori32); break;
  case JT_XOR: fn = pick(w64, &JaiCompilerX64::encode_lxori64, &JaiCompilerX64::encode_lxori32); break;
  case JT_SHL: fn = pick(w64, &JaiCompilerX64::encode_shli64, &JaiCompilerX64::encode_shli32); break;
  case JT_UDIV:
    fn = pick(w64, &JaiCompilerX64::encode_udivi64, &JaiCompilerX64::encode_udivi32);
    pa = widen(std::move(pa), in.ty, false);
    pb = widen(std::move(pb), in.ty, false);
    break;
  case JT_UREM:
    fn = pick(w64, &JaiCompilerX64::encode_uremi64, &JaiCompilerX64::encode_uremi32);
    pa = widen(std::move(pa), in.ty, false);
    pb = widen(std::move(pb), in.ty, false);
    break;
  case JT_SDIV:
    fn = pick(w64, &JaiCompilerX64::encode_sdivi64, &JaiCompilerX64::encode_sdivi32);
    pa = widen(std::move(pa), in.ty, true);
    pb = widen(std::move(pb), in.ty, true);
    break;
  case JT_SREM:
    fn = pick(w64, &JaiCompilerX64::encode_sremi64, &JaiCompilerX64::encode_sremi32);
    pa = widen(std::move(pa), in.ty, true);
    pb = widen(std::move(pb), in.ty, true);
    break;
  case JT_LSHR:
    fn = pick(w64, &JaiCompilerX64::encode_shri64, &JaiCompilerX64::encode_shri32);
    pa = widen(std::move(pa), in.ty, false);
    break;
  case JT_ASHR:
    fn = pick(w64, &JaiCompilerX64::encode_ashri64, &JaiCompilerX64::encode_ashri32);
    pa = widen(std::move(pa), in.ty, true);
    break;
  case JT_ROTL:
  case JT_ROTR: {
    static constexpr Bin rot[2][4] = {
        {&JaiCompilerX64::encode_roli8, &JaiCompilerX64::encode_roli16, &JaiCompilerX64::encode_roli32,
         &JaiCompilerX64::encode_roli64},
        {&JaiCompilerX64::encode_rori8, &JaiCompilerX64::encode_rori16, &JaiCompilerX64::encode_rori32,
         &JaiCompilerX64::encode_rori64},
    };
    fn = rot[in.sub == JT_ROTR][in.ty];
    break;
  }
  default: TPDE_LOG_ERR("tpde-direct: unknown binary operation {}", in.sub); return false;
  }

  bool symmetric = in.sub == JT_ADD || in.sub == JT_MUL || in.sub == JT_AND || in.sub == JT_OR || in.sub == JT_XOR;
  if (symmetric && pa.is_const() && !pb.is_const()) {
    // The encoders take an immediate only as the second operand.
    std::swap(pa, pb);
  }
  return (this->*fn)(std::move(pa), std::move(pb), pr);
}

bool JaiCompilerX64::compile_un(const JtInst &in, const u32 *ops, const u32 *res) {
  ValueRef a = this->val_ref(V(ops[0]));
  ValueRef r = this->result_ref(V(res[0]));
  ValuePartRef pr = r.part(0);
  bool w64 = in.ty == JT_I64 || in.ty == JT_F64;

  switch (in.sub) {
  case JT_NEG:
    return w64 ? encode_subi64(konst(0, JT_I64), a.part(0), pr) : encode_subi32(konst(0, JT_I32), a.part(0), pr);
  case JT_NOT:
    return w64 ? encode_lxori64(a.part(0), konst(~u64{0}, JT_I64), pr)
               : encode_lxori32(a.part(0), konst(0xffff'ffff, JT_I32), pr);
  case JT_FNEG: return w64 ? encode_fnegf64(a.part(0), pr) : encode_fnegf32(a.part(0), pr);
  case JT_SQRT: return w64 ? encode_sqrtf64(a.part(0), pr) : encode_sqrtf32(a.part(0), pr);
  case JT_FABS: return w64 ? encode_fabsf64(a.part(0), pr) : encode_fabsf32(a.part(0), pr);
  case JT_POPCNT:
    return w64 ? encode_ctpopi64(a.part(0), pr) : encode_ctpopi32(widen(a.part(0), in.ty, false), pr);
  case JT_CTLZ: {
    static constexpr Un fns[4] = {&JaiCompilerX64::encode_ctlzi8, &JaiCompilerX64::encode_ctlzi16,
                                  &JaiCompilerX64::encode_ctlzi32, &JaiCompilerX64::encode_ctlzi64};
    return (this->*fns[in.ty])(a.part(0), pr);
  }
  case JT_CTTZ: {
    static constexpr Un fns[4] = {&JaiCompilerX64::encode_cttzi8, &JaiCompilerX64::encode_cttzi16,
                                  &JaiCompilerX64::encode_cttzi32, &JaiCompilerX64::encode_cttzi64};
    return (this->*fns[in.ty])(a.part(0), pr);
  }
  case JT_BSWAP:
    switch (in.ty) {
    case JT_I8: pr.set_value(a.part(0)); return true;
    case JT_I16: return encode_bswapi16(a.part(0), pr);
    case JT_I32: return encode_bswapi32(a.part(0), pr);
    default: return encode_bswapi64(a.part(0), pr);
    }
  default: TPDE_LOG_ERR("tpde-direct: unknown unary operation {}", in.sub); return false;
  }
}

bool JaiCompilerX64::compile_cmp(const JtInst &in, const u32 *ops, const u32 *res) {
  ValueRef a = this->val_ref(V(ops[0]));
  ValueRef b = this->val_ref(V(ops[1]));
  ValueRef r = this->result_ref(V(res[0]));
  ValuePartRef pr = r.part(0);

  if (ty_float(in.ty)) {
    bool f64 = in.ty == JT_F64;
    Bin fn = nullptr;
    switch (in.sub) {
    case JT_FEQ: fn = pick(f64, &JaiCompilerX64::encode_fcmp_oeq_double, &JaiCompilerX64::encode_fcmp_oeq_float); break;
    case JT_FNE: fn = pick(f64, &JaiCompilerX64::encode_fcmp_une_double, &JaiCompilerX64::encode_fcmp_une_float); break;
    case JT_FLT: fn = pick(f64, &JaiCompilerX64::encode_fcmp_olt_double, &JaiCompilerX64::encode_fcmp_olt_float); break;
    case JT_FLE: fn = pick(f64, &JaiCompilerX64::encode_fcmp_ole_double, &JaiCompilerX64::encode_fcmp_ole_float); break;
    case JT_FGT: fn = pick(f64, &JaiCompilerX64::encode_fcmp_ogt_double, &JaiCompilerX64::encode_fcmp_ogt_float); break;
    case JT_FGE: fn = pick(f64, &JaiCompilerX64::encode_fcmp_oge_double, &JaiCompilerX64::encode_fcmp_oge_float); break;
    default: TPDE_LOG_ERR("tpde-direct: unknown float comparison {}", in.sub); return false;
    }
    return (this->*fn)(a.part(0), b.part(0), pr);
  }

  // Signed predicates compare sign-extended narrow operands, the others zero-extended ones.
  static constexpr Bin fns[10][2] = {
      {&JaiCompilerX64::encode_icmp_eqi32, &JaiCompilerX64::encode_icmp_eqi64},
      {&JaiCompilerX64::encode_icmp_nei32, &JaiCompilerX64::encode_icmp_nei64},
      {&JaiCompilerX64::encode_icmp_slti32, &JaiCompilerX64::encode_icmp_slti64},
      {&JaiCompilerX64::encode_icmp_slei32, &JaiCompilerX64::encode_icmp_slei64},
      {&JaiCompilerX64::encode_icmp_sgti32, &JaiCompilerX64::encode_icmp_sgti64},
      {&JaiCompilerX64::encode_icmp_sgei32, &JaiCompilerX64::encode_icmp_sgei64},
      {&JaiCompilerX64::encode_icmp_ulti32, &JaiCompilerX64::encode_icmp_ulti64},
      {&JaiCompilerX64::encode_icmp_ulei32, &JaiCompilerX64::encode_icmp_ulei64},
      {&JaiCompilerX64::encode_icmp_ugti32, &JaiCompilerX64::encode_icmp_ugti64},
      {&JaiCompilerX64::encode_icmp_ugei32, &JaiCompilerX64::encode_icmp_ugei64},
  };
  if (in.sub > JT_UGE) {
    TPDE_LOG_ERR("tpde-direct: unknown integer comparison {}", in.sub);
    return false;
  }
  bool sign = in.sub >= JT_SLT && in.sub <= JT_SGE;
  ValuePartRef pa = widen(a.part(0), in.ty, sign);
  ValuePartRef pb = widen(b.part(0), in.ty, sign);
  return (this->*fns[in.sub][in.ty == JT_I64])(std::move(pa), std::move(pb), pr);
}

bool JaiCompilerX64::compile_conv(const JtInst &in, const u32 *ops, const u32 *res) {
  ValueRef src = this->val_ref(V(ops[0]));
  ValueRef r = this->result_ref(V(res[0]));
  u8 from = in.flags, to = in.ty;

  switch (in.sub) {
  case JT_TRUNC: r.part(0).set_value(src.part(0)); return true;
  case JT_ZEXT:
  case JT_SEXT: {
    u32 bits = std::max(ty_bits(to), 32u);
    r.part(0).set_value(src.part(0).into_extended(in.sub == JT_SEXT, ty_bits(from), bits));
    return true;
  }
  case JT_FEXT: return encode_f32tof64(src.part(0), r.part(0));
  case JT_FTRUNC: return encode_f64tof32(src.part(0), r.part(0));
  case JT_FTOS:
  case JT_FTOU: {
    static constexpr Un fns[2][2][2] = {
        // [unsigned][from f64][to i64]
        {{&JaiCompilerX64::encode_f32toi32_sat, &JaiCompilerX64::encode_f32toi64_sat},
         {&JaiCompilerX64::encode_f64toi32_sat, &JaiCompilerX64::encode_f64toi64_sat}},
        {{&JaiCompilerX64::encode_f32tou32_sat, &JaiCompilerX64::encode_f32tou64_sat},
         {&JaiCompilerX64::encode_f64tou32_sat, &JaiCompilerX64::encode_f64tou64_sat}},
    };
    ValuePartRef pr = r.part(0);
    return (this->*fns[in.sub == JT_FTOU][from == JT_F64][to == JT_I64])(src.part(0), pr);
  }
  case JT_STOF:
  case JT_UTOF: {
    static constexpr Un fns[2][4][2] = {
        // [unsigned][from][to f64]
        {{&JaiCompilerX64::encode_i8tof32, &JaiCompilerX64::encode_i8tof64},
         {&JaiCompilerX64::encode_i16tof32, &JaiCompilerX64::encode_i16tof64},
         {&JaiCompilerX64::encode_i32tof32, &JaiCompilerX64::encode_i32tof64},
         {&JaiCompilerX64::encode_i64tof32, &JaiCompilerX64::encode_i64tof64}},
        {{&JaiCompilerX64::encode_u8tof32, &JaiCompilerX64::encode_u8tof64},
         {&JaiCompilerX64::encode_u16tof32, &JaiCompilerX64::encode_u16tof64},
         {&JaiCompilerX64::encode_u32tof32, &JaiCompilerX64::encode_u32tof64},
         {&JaiCompilerX64::encode_u64tof32, &JaiCompilerX64::encode_u64tof64}},
    };
    ValuePartRef pr = r.part(0);
    return (this->*fns[in.sub == JT_UTOF][from][to == JT_F64])(src.part(0), pr);
  }
  case JT_BITCAST: {
    ValuePartRef ps = src.part(0);
    ValuePartRef pr = r.part(0);
    if (ps.bank() == pr.bank()) {
      pr.set_value(std::move(ps));
    } else {
      AsmReg reg = ps.load_to_reg();
      this->mov(pr.alloc_reg(), reg, pr.part_size());
      pr.set_modified();
    }
    return true;
  }
  default: TPDE_LOG_ERR("tpde-direct: unknown conversion {}", in.sub); return false;
  }
}

bool JaiCompilerX64::compile_load(const JtInst &in, const u32 *ops, const u32 *res) {
  auto [pv, pp] = this->val_ref_single(V(ops[0]));
  GenericValuePart addr = address(pp);
  ValueRef r = this->result_ref(V(res[0]));
  switch (in.ty) {
  case JT_I8: return encode_loadi8_zext(std::move(addr), r.part(0));
  case JT_I16: return encode_loadi16_zext(std::move(addr), r.part(0));
  case JT_I32: return encode_loadi32_zext(std::move(addr), r.part(0));
  case JT_I64: return encode_loadi64(std::move(addr), r.part(0));
  case JT_F32: return encode_loadf32(std::move(addr), r.part(0));
  default: return encode_loadf64(std::move(addr), r.part(0));
  }
}

bool JaiCompilerX64::compile_store(const JtInst &in, const u32 *ops) {
  auto [pv, pp] = this->val_ref_single(V(ops[0]));
  GenericValuePart addr = address(pp);
  ValueRef v = this->val_ref(V(ops[1]));
  switch (in.ty) {
  case JT_I8: return encode_storei8(std::move(addr), v.part(0));
  case JT_I16: return encode_storei16(std::move(addr), v.part(0));
  case JT_I32: return encode_storei32(std::move(addr), v.part(0));
  case JT_I64: return encode_storei64(std::move(addr), v.part(0));
  case JT_F32: return encode_storef32(std::move(addr), v.part(0));
  default: return encode_storef64(std::move(addr), v.part(0));
  }
}

bool JaiCompilerX64::compile_call(const JtInst &in, const u32 *ops, const u32 *res) {
  bool indirect = in.flags & JT_CALL_INDIRECT;
  bool x87 = in.flags & JT_CALL_X87;
  u32 nargs = in.nops - (indirect ? 1 : 0) - (x87 ? 1 : 0);
  x64::CCAssignerSysV assigner{bool(in.flags & JT_CALL_VARARG)};
  CallBuilder cb{*this, assigner};
  for (u32 i = 0; i < nargs; ++i) {
    const JtArgAttr *attr = in.aux2 == ~0u ? nullptr : &m->arg_attrs[in.aux2 + i];
    if (attr && attr->size != 0) {
      cb.add_arg(CallArg{V(ops[i]), CallArg::Flag::byval, u8(attr->align), attr->size});
    } else {
      cb.add_arg(CallArg{V(ops[i])});
    }
  }
  // The x87 result's address is taken before the call, which evicts what registers hold.
  std::optional<ValueRef> x87_dst;
  if (x87) {
    x87_dst.emplace(this->val_ref(V(ops[nargs])));
  }
  if (indirect) {
    auto [tv, tp] = this->val_ref_single(V(ops[in.nops - 1]));
    cb.call(std::move(tp));
  } else {
    cb.call(syms[in.aux]);
  }
  if (x87_dst) {
    ValuePartRef dst = x87_dst->part(0);
    ASM(FSTPm80, FE_MEM(dst.load_to_reg(), 0, FE_NOREG, 0));
  }
  for (u32 i = 0; i < in.nres; ++i) {
    ValueRef r = this->result_ref(V(res[i]));
    cb.add_ret(r);
  }
  if (cb.has_error()) {
    TPDE_LOG_ERR("tpde-direct: a call passes or returns more than the registers hold");
    return false;
  }
  return true;
}

bool JaiCompilerX64::compile_overflow(const JtInst &in, const u32 *ops, const u32 *res) {
  using Fn = bool (Encode::*)(GenericValuePart &&, GenericValuePart &&, ValuePart &, ValuePart &);
  static constexpr Fn fns[6][4] = {
      {&JaiCompilerX64::encode_of_add_i8, &JaiCompilerX64::encode_of_add_i16, &JaiCompilerX64::encode_of_add_i32,
       &JaiCompilerX64::encode_of_add_i64},
      {&JaiCompilerX64::encode_of_add_u8, &JaiCompilerX64::encode_of_add_u16, &JaiCompilerX64::encode_of_add_u32,
       &JaiCompilerX64::encode_of_add_u64},
      {&JaiCompilerX64::encode_of_sub_i8, &JaiCompilerX64::encode_of_sub_i16, &JaiCompilerX64::encode_of_sub_i32,
       &JaiCompilerX64::encode_of_sub_i64},
      {&JaiCompilerX64::encode_of_sub_u8, &JaiCompilerX64::encode_of_sub_u16, &JaiCompilerX64::encode_of_sub_u32,
       &JaiCompilerX64::encode_of_sub_u64},
      {&JaiCompilerX64::encode_of_mul_i8, &JaiCompilerX64::encode_of_mul_i16, &JaiCompilerX64::encode_of_mul_i32,
       &JaiCompilerX64::encode_of_mul_i64},
      {&JaiCompilerX64::encode_of_mul_u8, &JaiCompilerX64::encode_of_mul_u16, &JaiCompilerX64::encode_of_mul_u32,
       &JaiCompilerX64::encode_of_mul_u64},
  };
  ValueRef a = this->val_ref(V(ops[0]));
  ValueRef b = this->val_ref(V(ops[1]));
  ValueRef value = this->result_ref(V(res[0]));
  ValueRef flag = this->result_ref(V(res[1]));
  ValuePartRef pv = value.part(0), pf = flag.part(0);
  return (this->*fns[in.sub][in.ty])(a.part(0), b.part(0), pv, pf);
}

// x86-64 orders every load and store but a store against a later load, so a load of any order is
// a plain load, a store is a plain one unless sequentially consistent (then an exchange), and the
// locked read-modify-writes are full barriers whatever order was asked for.
bool JaiCompilerX64::compile_atomic(const JtInst &in, const u32 *ops, const u32 *res) {
  using Load = bool (Encode::*)(GenericValuePart &&, ValuePart &);
  using Store = bool (Encode::*)(GenericValuePart &&, GenericValuePart &&);
  using Rmw = bool (Encode::*)(GenericValuePart &&, GenericValuePart &&, ValuePart &);
  using Cas = bool (Encode::*)(GenericValuePart &&, GenericValuePart &&, GenericValuePart &&, ValuePart &, ValuePart &);
  static constexpr Load loads[4] = {&JaiCompilerX64::encode_atomic_load_u8_mono, &JaiCompilerX64::encode_atomic_load_u16_mono,
                                    &JaiCompilerX64::encode_atomic_load_u32_mono, &JaiCompilerX64::encode_atomic_load_u64_mono};
  static constexpr Store stores[2][4] = {
      {&JaiCompilerX64::encode_atomic_store_u8_mono, &JaiCompilerX64::encode_atomic_store_u16_mono,
       &JaiCompilerX64::encode_atomic_store_u32_mono, &JaiCompilerX64::encode_atomic_store_u64_mono},
      {&JaiCompilerX64::encode_atomic_store_u8_seqcst, &JaiCompilerX64::encode_atomic_store_u16_seqcst,
       &JaiCompilerX64::encode_atomic_store_u32_seqcst, &JaiCompilerX64::encode_atomic_store_u64_seqcst},
  };
  static constexpr Rmw rmws[6][4] = {
      {&JaiCompilerX64::encode_atomic_xchg_u8_seqcst, &JaiCompilerX64::encode_atomic_xchg_u16_seqcst,
       &JaiCompilerX64::encode_atomic_xchg_u32_seqcst, &JaiCompilerX64::encode_atomic_xchg_u64_seqcst},
      {&JaiCompilerX64::encode_atomic_add_u8_seqcst, &JaiCompilerX64::encode_atomic_add_u16_seqcst,
       &JaiCompilerX64::encode_atomic_add_u32_seqcst, &JaiCompilerX64::encode_atomic_add_u64_seqcst},
      {&JaiCompilerX64::encode_atomic_sub_u8_seqcst, &JaiCompilerX64::encode_atomic_sub_u16_seqcst,
       &JaiCompilerX64::encode_atomic_sub_u32_seqcst, &JaiCompilerX64::encode_atomic_sub_u64_seqcst},
      {&JaiCompilerX64::encode_atomic_and_u8_seqcst, &JaiCompilerX64::encode_atomic_and_u16_seqcst,
       &JaiCompilerX64::encode_atomic_and_u32_seqcst, &JaiCompilerX64::encode_atomic_and_u64_seqcst},
      {&JaiCompilerX64::encode_atomic_or_u8_seqcst, &JaiCompilerX64::encode_atomic_or_u16_seqcst,
       &JaiCompilerX64::encode_atomic_or_u32_seqcst, &JaiCompilerX64::encode_atomic_or_u64_seqcst},
      {&JaiCompilerX64::encode_atomic_xor_u8_seqcst, &JaiCompilerX64::encode_atomic_xor_u16_seqcst,
       &JaiCompilerX64::encode_atomic_xor_u32_seqcst, &JaiCompilerX64::encode_atomic_xor_u64_seqcst},
  };
  static constexpr Cas cases[4] = {&JaiCompilerX64::encode_cmpxchg_u8_seqcst, &JaiCompilerX64::encode_cmpxchg_u16_seqcst,
                                   &JaiCompilerX64::encode_cmpxchg_u32_seqcst, &JaiCompilerX64::encode_cmpxchg_u64_seqcst};
  if (in.ty > JT_I64 || (in.op == JT_ATOMIC_RMW && in.sub > JT_ATOMIC_XOR)) {
    return false;
  }
  ValueRef addr = this->val_ref(V(ops[0]));
  switch (in.op) {
  case JT_ATOMIC_LOAD: {
    ValueRef r = this->result_ref(V(res[0]));
    ValuePartRef pr = r.part(0);
    return (this->*loads[in.ty])(addr.part(0), pr);
  }
  case JT_ATOMIC_STORE: {
    ValueRef v = this->val_ref(V(ops[1]));
    return (this->*stores[in.sub ? 1 : 0][in.ty])(addr.part(0), v.part(0));
  }
  case JT_ATOMIC_RMW: {
    ValueRef v = this->val_ref(V(ops[1]));
    ValueRef r = this->result_ref(V(res[0]));
    ValuePartRef pr = r.part(0);
    return (this->*rmws[in.sub][in.ty])(addr.part(0), v.part(0), pr);
  }
  default: {
    ValueRef expected = this->val_ref(V(ops[1]));
    ValueRef desired = this->val_ref(V(ops[2]));
    ValueRef previous = this->result_ref(V(res[0]));
    ValueRef swapped = this->result_ref(V(res[1]));
    ValuePartRef pp = previous.part(0), ps = swapped.part(0);
    return (this->*cases[in.ty])(addr.part(0), expected.part(0), desired.part(0), pp, ps);
  }
  }
}

bool JaiCompilerX64::compile_check(const JtInst &in, const u32 *ops) {
  Stub stub{this->text_writer.label_create(), StubKind::Null, AsmReg::make_invalid(), AsmReg::make_invalid(), in.imm,
            in.aux};
  if (in.op == JT_CHECK_BOUNDS) {
    auto [iv, ip] = this->val_ref_single(V(ops[0]));
    auto [cv, cp] = this->val_ref_single(V(ops[1]));
    stub.kind = StubKind::Bounds;
    stub.a = ip.load_to_reg();
    stub.b = cp.load_to_reg();
    ASM(CMP64rr, stub.a, stub.b);
    this->generate_raw_jump(Jump::jae, stub.label);
  } else {
    auto [xv, xp] = this->val_ref_single(V(ops[0]));
    AsmReg reg = xp.load_to_reg();
    stub.a = reg;
    if (in.op == JT_CHECK_NULL) {
      ASM(CMP64ri, reg, 4096);
      this->generate_raw_jump(Jump::jb, stub.label);
    } else {
      stub.kind = StubKind::Zero;
      switch (in.ty) {
      case JT_I8: ASM(TEST8rr, reg, reg); break;
      case JT_I16: ASM(TEST16rr, reg, reg); break;
      case JT_I32: ASM(TEST32rr, reg, reg); break;
      default: ASM(TEST64rr, reg, reg); break;
      }
      this->generate_raw_jump(Jump::je, stub.label);
    }
  }
  stubs.push_back(stub);
  return true;
}

} // namespace
} // namespace jaic_tpde

struct JtCompiler {
  std::unique_ptr<jaic_tpde::JaiCompilerX64> compiler;
};

extern "C" {

JtCompiler *jt_compile_x64(const JtModule *module, char **error) {
  jaic_tpde::capture_begin();
  *error = nullptr;
  auto compiler = std::make_unique<jaic_tpde::JaiCompilerX64>(std::make_unique<jaic_tpde::JaiAdaptor>(module));
  if (!compiler->compile()) {
    *error = jaic_tpde::copy_string(jaic_tpde::capture_take("TPDE could not compile the module"));
    return nullptr;
  }
  return new JtCompiler{std::move(compiler)};
}

const JtFuncRange *jt_func_ranges(const JtCompiler *c, size_t *count) {
  *count = c->compiler->ranges.size();
  return c->compiler->ranges.data();
}

const JtLine *jt_lines(const JtCompiler *c, size_t *count) {
  *count = c->compiler->lines.size();
  return c->compiler->lines.data();
}

int jt_add_debug(JtCompiler *c, const JtDebugSection *sections, size_t count, char **error) {
  *error = nullptr;
  std::string message;
  if (!c->compiler->add_debug(sections, count, message)) {
    *error = jaic_tpde::copy_string(message);
    return 1;
  }
  return 0;
}

uint8_t *jt_finish(JtCompiler *c, size_t *size) {
  std::vector<uint8_t> object = c->compiler->assembler.build_object_file();
  delete c;
  auto *bytes = static_cast<uint8_t *>(std::malloc(object.size()));
  if (bytes) {
    std::memcpy(bytes, object.data(), object.size());
  }
  *size = bytes ? object.size() : 0;
  return bytes;
}

void jt_discard(JtCompiler *c) { delete c; }

void jt_free(void *p) { std::free(p); }

} // extern "C"
