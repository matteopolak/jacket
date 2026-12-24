// Ours: names the C++ library gives numbers and pointers
#include <cstddef>
#include <ios>
#include <limits>

struct Precision {
    std::streamsize digits;
    std::size_t count;
    std::ptrdiff_t step;
    std::nullptr_t none;
    std::ios_base::fmtflags format;
    std::float_round_style rounding;
    ::ptrdiff_t plain;
};
