// TPDE reports why it cannot compile something through spdlog. Its default logger is replaced
// once with a sink that appends each message to the calling thread's buffer, so a failed
// compile returns its own messages even while other threads compile other modules. Shared by
// both entry points (shim.cpp and jai/), which would otherwise replace each other's logger.
#pragma once

#include <string>

namespace jaic_tpde {

// Install the logger (once per process) and clear this thread's messages.
void capture_begin();
// This thread's messages since capture_begin, or `fallback` when there are none.
std::string capture_take(const char *fallback);
// A malloc'd copy of `text`, NUL-terminated, or null when out of memory.
char *copy_string(const std::string &text);

} // namespace jaic_tpde
