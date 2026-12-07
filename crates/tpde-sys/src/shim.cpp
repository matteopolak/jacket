// The C entry point of TPDE-LLVM for jaic: compile one LLVM module to an ELF object in memory.
//
// TPDE reports why it cannot compile something through spdlog. Its default logger is replaced
// once with a sink that appends each message to the calling thread's buffer, so a failed
// compile returns its own messages even while other threads compile other modules.

#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <mutex>
#include <string>
#include <vector>

#include <llvm/IR/Module.h>
#include <llvm/TargetParser/Triple.h>
#include <spdlog/sinks/callback_sink.h>
#include <spdlog/spdlog.h>

#include "tpde-llvm/LLVMCompiler.hpp"

namespace {

thread_local std::string messages;

void capture_messages() {
  static std::once_flag once;
  std::call_once(once, [] {
    auto sink = std::make_shared<spdlog::sinks::callback_sink_mt>(
        [](const spdlog::details::log_msg &msg) {
          if (!messages.empty()) {
            messages += '\n';
          }
          messages.append(msg.payload.data(), msg.payload.size());
        });
    auto logger = std::make_shared<spdlog::logger>("tpde", std::move(sink));
    logger->set_level(spdlog::level::err);
    spdlog::set_default_logger(std::move(logger));
  });
}

// A malloc'd copy of `text`, NUL-terminated.
char *copy_string(const std::string &text) {
  char *copy = static_cast<char *>(std::malloc(text.size() + 1));
  if (copy) {
    std::memcpy(copy, text.data(), text.size());
    copy[text.size()] = '\0';
  }
  return copy;
}

} // namespace

extern "C" {

// Compile `module` (an `LLVMModuleRef`) for its target triple. On success, `*object` holds the
// object file's `*size` bytes; on failure, `*error` holds why. Both are released with
// `jaic_tpde_free`. TPDE may rewrite the module while compiling it.
bool jaic_tpde_compile(void *module, uint8_t **object, size_t *size, char **error) {
  capture_messages();
  messages.clear();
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
    *error = copy_string(messages.empty() ? std::string("TPDE could not compile the module") : messages);
    messages.clear();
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
