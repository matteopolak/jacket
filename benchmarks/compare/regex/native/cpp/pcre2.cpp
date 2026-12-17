// PCRE2 with the JIT. UTF + UCP, so \w, \b and \p{..} are Unicode-aware.
#define PCRE2_CODE_UNIT_WIDTH 8
#include <pcre2.h>

#include "shim.h"

namespace {
struct Compiled {
    pcre2_code* code;
    pcre2_match_data* data;
    pcre2_match_context* context;
    pcre2_jit_stack* stack;
};
}  // namespace

SHIM_EXPORT void* SHIM(pcre2, compile)(int, const char* text, size_t length) {
    int error = 0;
    PCRE2_SIZE offset = 0;
    pcre2_code* code = pcre2_compile(reinterpret_cast<PCRE2_SPTR>(text), length, PCRE2_UTF | PCRE2_UCP, &error, &offset, nullptr);
    if (!code) return nullptr;
    if (pcre2_jit_compile(code, PCRE2_JIT_COMPLETE) != 0) {
        pcre2_code_free(code);
        return nullptr;
    }
    auto* compiled = new Compiled;
    compiled->code = code;
    compiled->data = pcre2_match_data_create_from_pattern(code, nullptr);
    compiled->context = pcre2_match_context_create(nullptr);
    compiled->stack = pcre2_jit_stack_create(32 * 1024, 16 * 1024 * 1024, nullptr);
    pcre2_jit_stack_assign(compiled->context, nullptr, compiled->stack);
    return compiled;
}

SHIM_EXPORT void SHIM(pcre2, free)(void* handle) {
    auto* compiled = static_cast<Compiled*>(handle);
    if (!compiled) return;
    pcre2_match_data_free(compiled->data);
    pcre2_match_context_free(compiled->context);
    pcre2_jit_stack_free(compiled->stack);
    pcre2_code_free(compiled->code);
    delete compiled;
}

SHIM_EXPORT int64_t SHIM(pcre2, count_all)(void* handle, const char* text, size_t length) {
    auto* c = static_cast<Compiled*>(handle);
    int64_t count = 0;
    PCRE2_SIZE pos = 0;
    while (pos <= length) {
        int rc = pcre2_jit_match(c->code, reinterpret_cast<PCRE2_SPTR>(text), length, pos, 0, c->data, c->context);
        if (rc < 0) break;
        PCRE2_SIZE* ov = pcre2_get_ovector_pointer(c->data);
        count++;
        pos = ov[1] == ov[0] ? ov[1] + 1 : ov[1];
    }
    return count;
}

SHIM_EXPORT int SHIM(pcre2, match)(void* handle, const char* text, size_t length, int) {
    auto* c = static_cast<Compiled*>(handle);
    return pcre2_jit_match(c->code, reinterpret_cast<PCRE2_SPTR>(text), length, 0, 0, c->data, c->context) >= 0 ? 1 : 0;
}
