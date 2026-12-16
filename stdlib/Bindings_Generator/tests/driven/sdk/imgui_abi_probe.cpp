#include "imgui.h"
#include <cstddef>
#include <cstdint>
#include <cstdlib>
#include <type_traits>

using Items = ImVector<ImGuiTextFilterItem>;
static_assert(std::is_standard_layout<ImGuiTextFilter>::value);
static_assert(std::is_standard_layout<Items>::value);

extern "C" uint64_t binding_imgui_size(unsigned record) {
    switch (record) {
        case 0: return sizeof(ImGuiTextFilter);
        case 1: return sizeof(Items);
        default: std::abort();
    }
}
extern "C" uint64_t binding_imgui_offset(unsigned field) {
    switch (field) {
        case 0: return offsetof(ImGuiTextFilter, InputBuf);
        case 1: return offsetof(ImGuiTextFilter, _CountExclude);
        case 2: return offsetof(ImGuiTextFilter, _Items);
        case 3: return offsetof(Items, Data);
        default: std::abort();
    }
}
