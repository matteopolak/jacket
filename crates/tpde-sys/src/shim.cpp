// The C entry point of TPDE-LLVM for jaic: compile one LLVM module to an ELF object in memory.
//
// TPDE's messages are captured per thread (capture.hpp).

#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <string>
#include <vector>

#include <llvm/IR/Module.h>
#include <llvm/TargetParser/Triple.h>

#include "capture.hpp"
#include "tpde-llvm/LLVMCompiler.hpp"

using jaic_tpde::copy_string;

extern "C" {

// Compile `module` (an `LLVMModuleRef`) for its target triple. On success, `*object` holds the
// object file's `*size` bytes; on failure, `*error` holds why. Both are released with
// `jaic_tpde_free`. TPDE may rewrite the module while compiling it.
bool jaic_tpde_compile(void *module, uint8_t **object, size_t *size, char **error) {
  jaic_tpde::capture_begin();
  *object = nullptr;
  *size = 0;
  *error = nullptr;

  llvm::Module &mod = *reinterpret_cast<llvm::Module *>(module);
  const llvm::Triple &triple = mod.getTargetTriple();
  std::unique_ptr<tpde_llvm::LLVMCompiler> compiler = tpde_llvm::LLVMCompiler::create(triple);
  if (!compiler) {
    *error = copy_string("TPDE cannot write objects for " + triple.str());
    return false;
  }

  std::vector<uint8_t> buffer;
  if (!compiler->compile_to_elf(mod, buffer)) {
    *error = copy_string(jaic_tpde::capture_take("TPDE could not compile the module"));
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
