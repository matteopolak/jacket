// Hyperscan or Vectorscan (block mode). It reports every match end instead of leftmost-first non-overlapping
// matches, so with start-of-match reporting a match is counted only when it starts at or after the end of the one
// before. It has no capture groups. Unicode classes (UCP) first; when a pattern is unsupported or too large with them,
// the ASCII classes are used.
#include <hs/hs.h>

#include <string>

#include "shim.h"

namespace {
struct Compiled {
    hs_database_t* database;
    hs_scratch_t* scratch;
};

struct Count {
    int64_t count = 0;
    unsigned long long last_end = 0;
};

int on_match(unsigned, unsigned long long from, unsigned long long to, unsigned, void* context) {
    auto* c = static_cast<Count*>(context);
    if (from >= c->last_end && to > from) {
        c->count++;
        c->last_end = to;
    }
    return 0;
}

int stop_at_first(unsigned, unsigned long long, unsigned long long, unsigned, void* context) {
    *static_cast<int*>(context) = 1;
    return 1;
}
}  // namespace

SHIM_EXPORT void* SHIM(hyperscan, compile)(int, const char* text, size_t length) {
    std::string pattern(text, length);
    const unsigned flags = HS_FLAG_UTF8 | HS_FLAG_UCP | HS_FLAG_SOM_LEFTMOST;
    for (unsigned f : {flags, flags & ~static_cast<unsigned>(HS_FLAG_UCP)}) {
        hs_database_t* database = nullptr;
        hs_compile_error_t* error = nullptr;
        if (hs_compile(pattern.c_str(), f, HS_MODE_BLOCK, nullptr, &database, &error) != HS_SUCCESS) {
            hs_free_compile_error(error);
            continue;
        }
        hs_scratch_t* scratch = nullptr;
        if (hs_alloc_scratch(database, &scratch) != HS_SUCCESS) {
            hs_free_database(database);
            return nullptr;
        }
        return new Compiled{database, scratch};
    }
    return nullptr;
}

SHIM_EXPORT void SHIM(hyperscan, free)(void* handle) {
    auto* c = static_cast<Compiled*>(handle);
    if (!c) return;
    hs_free_scratch(c->scratch);
    hs_free_database(c->database);
    delete c;
}

SHIM_EXPORT int64_t SHIM(hyperscan, count_all)(void* handle, const char* text, size_t length) {
    auto* c = static_cast<Compiled*>(handle);
    Count count;
    hs_scan(c->database, text, static_cast<unsigned>(length), 0, c->scratch, on_match, &count);
    return count.count;
}

SHIM_EXPORT int SHIM(hyperscan, match)(void* handle, const char* text, size_t length, int) {
    auto* c = static_cast<Compiled*>(handle);
    int found = 0;
    hs_scan(c->database, text, static_cast<unsigned>(length), 0, c->scratch, stop_at_first, &found);
    return found;
}
