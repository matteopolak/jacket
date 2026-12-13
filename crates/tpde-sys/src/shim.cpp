// The C entry point of TPDE-LLVM for jaic: compile one LLVM module to an ELF object in memory,
// optionally with sections that jaic builds from the compiled code, such as debug information.
//
// TPDE's messages are captured per thread (capture.hpp).

#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <span>
#include <string>
#include <vector>

#include <llvm/BinaryFormat/ELF.h>
#include <llvm/IR/DebugInfoMetadata.h>
#include <llvm/IR/Module.h>
#include <llvm/TargetParser/Triple.h>

#include "capture.hpp"
#include "sections.h"
#include "tpde-llvm/LLVMCompiler.hpp"

using jaic_tpde::copy_string;
using tpde_llvm::LLVMCompiler;

extern "C" {

// Where the code of a debug location starts, as an offset from its function's start.
typedef struct JaicCodeLine {
  uint32_t offset, line, col;
} JaicCodeLine;

// A compiled function: its `llvm::Function` (an `LLVMValueRef`), the starts of its debug
// locations' code, in address order, and its code size.
typedef struct JaicCodeFunc {
  void *function;
  const JaicCodeLine *lines;
  size_t nlines;
  uint32_t size, pad;
} JaicCodeFunc;

// Builds the sections to add to the object from the compiled functions; a relocation's symbol
// target indexes `funcs`. The sections stay alive until jaic_tpde_compile returns. Returning
// false fails the compile; the callback keeps its own message.
typedef bool (*JaicMakeSections)(void *context, const JaicCodeFunc *funcs, size_t count,
                                 const JtDebugSection **sections, size_t *nsections);

} // extern "C"

namespace {

// The ELF relocation types of 4- and 8-byte absolute addresses.
struct AbsoluteRelocs {
  uint32_t four, eight;
};

AbsoluteRelocs absolute_relocs(const llvm::Triple &triple) {
  if (triple.getArch() == llvm::Triple::aarch64) {
    return {llvm::ELF::R_AARCH64_ABS32, llvm::ELF::R_AARCH64_ABS64};
  }
  return {llvm::ELF::R_X86_64_32, llvm::ELF::R_X86_64_64};
}

// Ask `make` for the sections of the compiled functions `code`, in TPDE-LLVM's form. On a
// relocation out of its section or naming nothing, sets `failure`.
bool make_sections(JaicMakeSections make, void *context, AbsoluteRelocs types,
                   std::span<const LLVMCompiler::FuncCode> code,
                   std::vector<LLVMCompiler::ExtraSection> &out, std::string &failure) {
  std::vector<std::vector<JaicCodeLine>> lines(code.size());
  std::vector<JaicCodeFunc> funcs;
  funcs.reserve(code.size());
  for (size_t i = 0; i < code.size(); ++i) {
    lines[i].reserve(code[i].lines.size());
    for (const auto &[offset, loc] : code[i].lines) {
      lines[i].push_back({offset, loc->getLine(), loc->getColumn()});
    }
    funcs.push_back({const_cast<llvm::Function *>(code[i].func), lines[i].data(), lines[i].size(),
                     code[i].size, 0});
  }

  const JtDebugSection *sections = nullptr;
  size_t count = 0;
  if (!make(context, funcs.data(), funcs.size(), &sections, &count)) {
    return false;
  }

  for (size_t i = 0; i < count; ++i) {
    const JtDebugSection &raw = sections[i];
    LLVMCompiler::ExtraSection &section = out.emplace_back();
    section.name = {raw.name, raw.name_len};
    section.bytes = {raw.bytes, raw.size};
    for (uint32_t r = 0; r < raw.nrelocs; ++r) {
      const JtDebugReloc &rel = raw.relocs[r];
      if ((rel.size != 4 && rel.size != 8) || rel.offset + rel.size > raw.size ||
          rel.target >= (rel.to_section ? count : code.size())) {
        failure = "invalid relocation in section " + std::string(section.name);
        return false;
      }
      section.relocs.push_back({
          .offset = rel.offset,
          .addend = rel.addend,
          .func = rel.to_section ? nullptr : code[rel.target].func,
          .section = rel.to_section ? rel.target : 0,
          .type = rel.size == 4 ? types.four : types.eight,
      });
    }
  }
  return true;
}

} // namespace

extern "C" {

// Compile `module` (an `LLVMModuleRef`) for its target triple, adding the sections `make` builds
// when it is not null. On success, `*object` holds the object file's `*size` bytes; on failure,
// `*error` holds why. Both are released with `jaic_tpde_free`. TPDE may rewrite the module while
// compiling it.
bool jaic_tpde_compile(void *module, JaicMakeSections make, void *context, uint8_t **object,
                       size_t *size, char **error) {
  jaic_tpde::capture_begin();
  *object = nullptr;
  *size = 0;
  *error = nullptr;

  llvm::Module &mod = *reinterpret_cast<llvm::Module *>(module);
  const llvm::Triple &triple = mod.getTargetTriple();
  std::unique_ptr<LLVMCompiler> compiler = LLVMCompiler::create(triple);
  if (!compiler) {
    *error = copy_string("TPDE cannot write objects for " + triple.str());
    return false;
  }

  std::vector<uint8_t> buffer;
  std::string failure;
  bool compiled = false;
  if (make) {
    AbsoluteRelocs types = absolute_relocs(triple);
    compiled = compiler->compile_to_elf(
        mod, buffer, [&](std::span<const LLVMCompiler::FuncCode> code,
            std::vector<LLVMCompiler::ExtraSection> &sections) {
          return make_sections(make, context, types, code, sections, failure);
        });
  } else {
    compiled = compiler->compile_to_elf(mod, buffer);
  }
  if (!compiled) {
    *error = copy_string(failure.empty()
                             ? jaic_tpde::capture_take("TPDE could not compile the module")
                             : failure);
    return false;
  }

  *object = static_cast<uint8_t *>(std::malloc(buffer.size()));
  if (!*object) {
    *error = copy_string("out of memory for the object file");
    return false;
  }
  std::memcpy(*object, buffer.data(), buffer.size());
  *size = buffer.size();
  return true;
}

void jaic_tpde_free(void *pointer) { std::free(pointer); }

} // extern "C"
