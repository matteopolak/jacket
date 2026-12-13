// TPDE's view of a flat jaic module (jai_tpde.h): functions, blocks, instructions and values are
// indices into the module's arrays. Values are numbered across the module; a function's local
// index of a value is its distance from the function's first value. Constants and stack slots
// are values without a defining instruction, so liveness analysis skips them: constants are
// TPDE's special values, slots its static allocas.
#pragma once

#include <ranges>
#include <span>
#include <string_view>
#include <vector>

#include "jai_tpde.h"
#include "tpde/IRAdaptor.hpp"
#include "tpde/ValLocalIdx.hpp"
#include "tpde/base.hpp"

namespace jaic_tpde {

using tpde::u32;
using tpde::u64;

struct JaiAdaptor {
  enum class IRValueRef : u32 {};
  enum class IRInstRef : u32 {};
  enum class IRBlockRef : u32 {};
  enum class IRFuncRef : u32 {};

  static constexpr IRValueRef INVALID_VALUE_REF = IRValueRef(~0u);
  static constexpr IRBlockRef INVALID_BLOCK_REF = IRBlockRef(~0u);
  static constexpr IRFuncRef INVALID_FUNC_REF = IRFuncRef(~0u);

  static constexpr bool TPDE_PROVIDES_HIGHEST_VAL_IDX = true;
  static constexpr bool TPDE_LIVENESS_VISIT_ARGS = true;

  const JtModule *m;
  const JtFunc *cur = nullptr;
  std::vector<u32> info, info2; // per block, for the analyzer

  explicit JaiAdaptor(const JtModule *m) : m(m) {
    u32 blocks = 0;
    for (u32 i = 0; i < m->nfuncs; ++i) {
      blocks = std::max(blocks, m->funcs[i].first_block + m->funcs[i].nblocks);
    }
    info.resize(blocks);
    info2.resize(blocks);
  }

  const JtVal &val(IRValueRef v) const { return m->vals[u32(v)]; }
  const JtInst &inst(IRInstRef i) const { return m->insts[u32(i)]; }
  const JtSym &func_sym(IRFuncRef f) const { return m->syms[m->funcs[u32(f)].sym]; }

  u32 func_count() const { return m->nfuncs; }

  auto funcs() const {
    return std::views::iota(u32{0}, m->nfuncs) | std::views::transform([](u32 f) { return IRFuncRef(f); });
  }

  auto funcs_to_compile() const { return funcs(); }

  std::string_view func_link_name(IRFuncRef f) const { return {func_sym(f).name, func_sym(f).len}; }

  static bool func_extern(IRFuncRef) { return false; }

  bool func_only_local(IRFuncRef f) const { return !(func_sym(f).flags & JT_SYM_GLOBAL); }

  static bool func_has_weak_linkage(IRFuncRef) { return false; }

  static bool cur_needs_unwind_info() { return true; }

  static bool cur_is_vararg() { return false; }

  u32 cur_highest_val_idx() const { return cur->nvals == 0 ? 0 : cur->nvals - 1; }

  auto cur_args() const {
    return std::views::iota(cur->first_val, cur->first_val + cur->nparams) |
           std::views::transform([](u32 v) { return IRValueRef(v); });
  }

  // A by-value C aggregate parameter (System V `byval`); x86-64 needs no `sret` mark, the hidden
  // result pointer is the first integer argument.
  const JtArgAttr *cur_arg_attr(u32 idx) const {
    return cur->first_param_attr == ~0u ? nullptr : &m->arg_attrs[cur->first_param_attr + idx];
  }
  bool cur_arg_is_byval(u32 idx) const { return cur_arg_attr(idx) && cur_arg_attr(idx)->size != 0; }
  u32 cur_arg_byval_align(u32 idx) const { return cur_arg_attr(idx) ? cur_arg_attr(idx)->align : 0; }
  u32 cur_arg_byval_size(u32 idx) const { return cur_arg_attr(idx) ? cur_arg_attr(idx)->size : 0; }
  static bool cur_arg_is_sret(u32) { return false; }

  auto cur_static_allocas() const {
    return std::views::iota(cur->first_val, cur->first_val + cur->nvals) |
           std::views::filter([vals = m->vals](u32 v) { return vals[v].kind == JT_SLOT; }) |
           std::views::transform([](u32 v) { return IRValueRef(v); });
  }

  static bool cur_has_dynamic_alloca() { return false; }

  IRBlockRef cur_entry_block() const { return IRBlockRef(cur->first_block); }

  auto cur_blocks() const {
    return std::views::iota(cur->first_block, cur->first_block + cur->nblocks) |
           std::views::transform([](u32 b) { return IRBlockRef(b); });
  }

  auto block_succs(IRBlockRef b) const {
    const JtBlock &block = m->blocks[u32(b)];
    return std::span(m->succs + block.first_succ, block.nsuccs) |
           std::views::transform([](u32 s) { return IRBlockRef(s); });
  }

  auto block_insts(IRBlockRef b) const {
    const JtBlock &block = m->blocks[u32(b)];
    return std::views::iota(block.first_inst, block.first_inst + block.ninsts) |
           std::views::transform([](u32 i) { return IRInstRef(i); });
  }

  static auto block_phis(IRBlockRef) { return std::views::empty<IRValueRef>; }

  u32 block_info(IRBlockRef b) const { return info[u32(b)]; }
  void block_set_info(IRBlockRef b, u32 value) { info[u32(b)] = value; }
  u32 block_info2(IRBlockRef b) const { return info2[u32(b)]; }
  void block_set_info2(IRBlockRef b, u32 value) { info2[u32(b)] = value; }

  static std::string_view block_fmt_ref(IRBlockRef) { return "block"; }
  static std::string_view value_fmt_ref(IRValueRef) { return "value"; }
  static std::string_view inst_fmt_ref(IRInstRef) { return "instruction"; }

  tpde::ValLocalIdx val_local_idx(IRValueRef v) const { return tpde::ValLocalIdx(u32(v) - cur->first_val); }

  bool val_ignore_in_liveness_analysis(IRValueRef v) const { return val(v).kind != JT_VALUE; }

  static bool val_is_phi(IRValueRef) { return false; }

  struct PHIRef {
    u32 incoming_count() const { return 0; }
    IRValueRef incoming_val_for_slot(u32) const { return INVALID_VALUE_REF; }
    IRBlockRef incoming_block_for_slot(u32) const { return INVALID_BLOCK_REF; }
    IRValueRef incoming_val_for_block(IRBlockRef) const { return INVALID_VALUE_REF; }
  };

  static PHIRef val_as_phi(IRValueRef) { return {}; }

  u32 val_alloca_size(IRValueRef v) const { return u32(val(v).bits); }
  u32 val_alloca_align(IRValueRef v) const { return val(v).align; }

  auto inst_operands(IRInstRef i) const {
    const JtInst &in = inst(i);
    return std::span(m->refs + in.refs, in.nops) | std::views::transform([](u32 v) { return IRValueRef(v); });
  }

  auto inst_results(IRInstRef i) const {
    const JtInst &in = inst(i);
    return std::span(m->refs + in.refs + in.nops, in.nres) |
           std::views::transform([](u32 v) { return IRValueRef(v); });
  }

  static bool inst_fused(IRInstRef) { return false; }

  static void start_compile() {}
  static void end_compile() {}

  bool switch_func(IRFuncRef f) {
    cur = &m->funcs[u32(f)];
    return true;
  }

  void reset() { cur = nullptr; }
};

static_assert(tpde::IRAdaptor<JaiAdaptor>);

} // namespace jaic_tpde
