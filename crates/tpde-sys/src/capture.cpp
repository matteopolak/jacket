#include "capture.hpp"

#include <cstdlib>
#include <cstring>
#include <memory>
#include <mutex>

#include <spdlog/sinks/callback_sink.h>
#include <spdlog/spdlog.h>

namespace jaic_tpde {
namespace {

thread_local std::string messages;

} // namespace

void capture_begin() {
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
  messages.clear();
}

std::string capture_take(const char *fallback) {
  std::string text = messages.empty() ? std::string(fallback) : std::move(messages);
  messages.clear();
  return text;
}

char *copy_string(const std::string &text) {
  char *copy = static_cast<char *>(std::malloc(text.size() + 1));
  if (copy) {
    std::memcpy(copy, text.data(), text.size());
    copy[text.size()] = '\0';
  }
  return copy;
}

} // namespace jaic_tpde
