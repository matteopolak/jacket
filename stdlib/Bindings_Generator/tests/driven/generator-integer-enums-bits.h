// An integer typedef `XFlags` next to a C enum `XFlagBits` is that enum, written as flags.
typedef unsigned int FbFlags;

typedef enum FbQueueFlagBits {
    FB_QUEUE_GRAPHICS_BIT = 0x1,
    FB_QUEUE_COMPUTE_BIT = 0x2,
    FB_QUEUE_TRANSFER_BIT = 0x4,
    FB_QUEUE_FLAG_BITS_MAX_ENUM = 0x7FFFFFFF
} FbQueueFlagBits;
typedef FbFlags FbQueueFlags;

// No `FbOrphanFlagBits`: the typedef stays an integer.
typedef FbFlags FbOrphanFlags;

// The bits are the size of the typedef's type, or the typedef stays an integer.
typedef enum FbWideFlagBits { FB_WIDE_A = 1, FB_WIDE_B = 2 } FbWideFlagBits;
typedef unsigned long long FbWideFlags;

// A vendor suffix follows both names: `XFlagsEXT` and `XFlagBitsEXT`.
typedef enum FbSeverityFlagBitsEXT {
    FB_SEVERITY_VERBOSE_BIT_EXT = 0x1,
    FB_SEVERITY_INFO_BIT_EXT = 0x10,
    FB_SEVERITY_WARNING_BIT_EXT = 0x100,
    FB_SEVERITY_FLAG_BITS_MAX_ENUM_EXT = 0x7FFFFFFF
} FbSeverityFlagBitsEXT;
typedef FbFlags FbSeverityFlagsEXT;

struct FbInfo {
    FbSeverityFlagsEXT severity;
    FbQueueFlags queues;
    FbQueueFlagBits first;
    FbOrphanFlags orphan;
    FbWideFlags wide;
};
