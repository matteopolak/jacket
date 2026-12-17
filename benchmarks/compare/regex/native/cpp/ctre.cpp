// CTRE, compiled by the C++ compiler: header-only, C++20, every pattern is a template argument, so `compile` only
// picks the pattern by its index and the compile column of the comparison is the C++ build. Input is UTF-8
// (`std::u8string_view`) with <ctre-unicode.hpp>; CTRE's \w and \b are ASCII only, as in RE2.
// The patterns are those of benches/native-common.jai, in the same order.
#include <ctre-unicode.hpp>

#include <string_view>

#include "shim.h"

namespace {
using View = std::u8string_view;

template <ctll::fixed_string P>
int64_t count(View text) {
    int64_t n = 0;
    for (auto m : ctre::search_all<P>(text)) {
        (void)m;
        n++;
    }
    return n;
}

template <ctll::fixed_string P>
int found(View text, int captures) {
    auto m = ctre::search<P>(text);
    if (captures) {
        // Reading a group is what a program that uses captures does.
        volatile auto sink = m ? m.template get<0>().size() : 0;
        (void)sink;
    }
    return m ? 1 : 0;
}
}  // namespace

// The pattern tables: the patterns are written as the Jai strings are, after the escapes of both languages.
#define PATTERNS(X)                                                                                                    \
    X(0, "^(\\S+) \\S+ \\S+ \\[([\\w/:]+ \\+\\d{4})\\] \"(\\w+) (\\S+) [^\"]*\" (\\d{3}) (\\d+)")                       \
    X(1, "\" [45]\\d\\d ")                                                                                              \
    X(2, "[A-Za-z0-9._%+\\-]+@[A-Za-z0-9.\\-]+\\.[A-Za-z]{2,}")                                                            \
    X(3, "https?://[^\\s\"<>]+")                                                                                        \
    X(4, "Sherlock|Holmes|Watson|Irene|Adler")                                                                          \
    X(5, "[a-zA-Z]+ing")

SHIM_EXPORT void* SHIM(ctre, compile)(int pattern, const char*, size_t) {
    // The handle is the pattern's index plus one; there is nothing to build at run time.
    return pattern >= 0 && pattern <= 5 ? reinterpret_cast<void*>(static_cast<intptr_t>(pattern) + 1) : nullptr;
}

SHIM_EXPORT void SHIM(ctre, free)(void*) {}

SHIM_EXPORT int64_t SHIM(ctre, count_all)(void* handle, const char* text, size_t length) {
    View view(reinterpret_cast<const char8_t*>(text), length);
    switch (reinterpret_cast<intptr_t>(handle) - 1) {
#define X(id, pattern) case id: return count<pattern>(view);
        PATTERNS(X)
#undef X
    }
    return -1;
}

SHIM_EXPORT int SHIM(ctre, match)(void* handle, const char* text, size_t length, int captures) {
    View view(reinterpret_cast<const char8_t*>(text), length);
    switch (reinterpret_cast<intptr_t>(handle) - 1) {
#define X(id, pattern) case id: return found<pattern>(view, captures);
        PATTERNS(X)
#undef X
    }
    return 0;
}
