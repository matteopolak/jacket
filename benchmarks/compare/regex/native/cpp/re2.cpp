// RE2. UTF-8 input, but RE2's \w and \b are ASCII only.
#include <re2/re2.h>

#include <string>

#include "shim.h"

SHIM_EXPORT void* SHIM(re2, compile)(int, const char* text, size_t length) {
    RE2::Options options;
    options.set_max_mem(512 << 20);
    RE2* re = new RE2(std::string(text, length), options);
    if (!re->ok()) {
        delete re;
        return nullptr;
    }
    return re;
}

SHIM_EXPORT void SHIM(re2, free)(void* re) { delete static_cast<RE2*>(re); }

SHIM_EXPORT int64_t SHIM(re2, count_all)(void* handle, const char* text, size_t length) {
    RE2& re = *static_cast<RE2*>(handle);
    re2::StringPiece input(text, length);
    int64_t count = 0;
    size_t pos = 0;
    re2::StringPiece match;
    while (pos <= length && re.Match(input, pos, length, RE2::UNANCHORED, &match, 1)) {
        count++;
        size_t end = static_cast<size_t>(match.data() - text) + match.size();
        pos = match.size() == 0 ? end + 1 : end;
    }
    return count;
}

SHIM_EXPORT int SHIM(re2, match)(void* handle, const char* text, size_t length, int captures) {
    RE2& re = *static_cast<RE2*>(handle);
    re2::StringPiece input(text, length);
    re2::StringPiece groups[8];
    int n = captures ? std::min(re.NumberOfCapturingGroups() + 1, 8) : 1;
    return re.Match(input, 0, length, RE2::UNANCHORED, groups, n) ? 1 : 0;
}
