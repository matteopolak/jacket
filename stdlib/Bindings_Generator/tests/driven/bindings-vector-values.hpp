// Values that hold a SIMD vector, passed and returned by value in every place C++ allows.
#if defined(__aarch64__) || defined(_M_ARM64)
#include <arm_neon.h>
typedef float32x4_t Lanes;
#else
#include <xmmintrin.h>
typedef __m128 Lanes;
#endif

struct alignas(16) Vec {
    union {
        Lanes lanes;
        float f[4];
    };

    Vec() = default;
    Vec(float x, float y, float z) : f{x, y, z, z} {}

    float sum() const { return f[0] + f[1] + f[2]; }
    Vec plus(Vec other) const { return Vec(f[0] + other.f[0], f[1] + other.f[1], f[2] + other.f[2]); }
    static Vec splat(float value) { return Vec(value, value, value); }
};

struct Box {
    Vec low;
    Vec high;
    int id;
};

Vec add(Vec a, Vec b);
Vec scale(const Vec &a, float by = 2.0f);
Lanes twice(Lanes a);
Box box_around(Vec center, float half);
float volume(Box box);
void offset(Vec &value, Vec by);

namespace seq {
template <typename T> struct Span {
    T *data;
    unsigned long long size;
};
int total(Span<const int> values);
Span<int> head(Span<int> all, int count);
int longest(const Span<const char *const> &names);
struct Pair {
    int left, right;
};
// Declared and never defined, so no C++ can use it.
inline int missing(int value);
// Array parameters of a type the namespace holds.
inline int across(const Pair pairs[2], const Pair grid[2][3]) { return pairs[1].left + grid[1][2].right; }
}

// A function template is no function, and neither is one of its specializations.
template <int N> inline int lane(Vec value) { return int(value.f[N]); }
template <> inline int lane<1>(Vec value) { return int(value.f[1]) + 100; }
template <> inline int lane<2>(Vec value) { return int(value.f[2]) + 200; }
template <typename T> inline T twin(T value) { return value + value; }
template <> inline int twin<int>(int value) { return value * 2; }

// Lifetime functions no compiler writes a symbol for, which C++ can only use in place.
#if defined(_MSC_VER)
#define ALWAYS __forceinline
#else
#define ALWAYS inline __attribute__((always_inline))
#endif
struct Counted {
    int value;
    ALWAYS Counted(int start) : value(start) {}
    ALWAYS ~Counted() { value = -1; }
};

// A base with no objects of its own, whose virtual destructor a derived one inlines.
struct Shape {
    virtual ~Shape() {}
    virtual int corners() const = 0;
};

// A virtual method that no procedure type can spell: the record stays, and only the method is left out.
struct Unseen;
struct Reader {
    Reader() : kind(5) {}
    virtual ~Reader();
    virtual void take(Unseen value) const;
    int kind;
};

struct Listener {
    Listener() {}
    virtual ~Listener() = default;
    virtual float weigh(Vec value) { return value.sum(); }
    float ask(Vec value) { return weigh(value); }
};
