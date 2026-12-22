// A C library restated in a namespace, as metal-cpp restates Metal: macros write the enums, and records have C++ functions.
#define OPTIONS(type, name) \
    using name = type;      \
    enum : name

namespace std {
template <class T>
struct function;

template <class R>
struct function<R()> {
    R *target;
};
}

namespace GPU {
enum class Format : long { None = 0, Rgba = 70, Unknown = -1 };

OPTIONS(unsigned long, Usage) { UsageRead = 1, UsageWrite = 2 };

struct Size {
    unsigned long width;
    unsigned long height;

    Size() = default;
    Size(unsigned long w, unsigned long h);
    static Size Make(unsigned long w, unsigned long h);
};

static const unsigned long Largest = static_cast<unsigned long>(-1);
static const unsigned long LargestInC = ((unsigned long)-1);

int Start(Size size, Usage usage);
extern "C" const char *const VersionName;

using Work = std::function<void()>;
void Later(const std::function<void()> &work);
}

extern "C" int GPUStart(GPU::Size, GPU::Usage);
extern "C" const char *const GPUVersionName;

GPU::Size GPU::Size::Make(unsigned long w, unsigned long h) {
    return Size(w, h);
}
