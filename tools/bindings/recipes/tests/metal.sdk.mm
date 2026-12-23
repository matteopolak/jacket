// The headers of Apple's SDK that metal-cpp restates, and that what metal.system.h declares in place of the SDK is laid
// out as the SDK has it. tools/bindings/sdk_check.py adds the layouts of the generated records.
#include <CoreFoundation/CoreFoundation.h>
#include <CoreGraphics/CoreGraphics.h>
#include <IOSurface/IOSurfaceRef.h>
#include <cstddef>
#include <cstdint>
#include <dispatch/dispatch.h>
#include <mach/mach.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#include <type_traits>

// The names metal.system.h defines as macros.
#undef INFINITY
#undef INTPTR_MAX
#undef INTPTR_MIN
#undef RTLD_DEFAULT
#undef UINTPTR_MAX
#undef __MAC_15_0
#undef __MAC_26_0

// The functions have C linkage, so they would be the SDK's own, declared again with other types. `Protocol` is a class
// that Objective-C has without a declaration.
#define Protocol stand_in_Protocol
#define dlsym stand_in_dlsym
#define objc_getProtocol stand_in_objc_getProtocol
#define objc_lookUpClass stand_in_objc_lookUpClass
#define sel_registerName stand_in_sel_registerName

namespace stand_in
{
#include "../metal.system.h"
}

#undef Protocol

#define SAME_LAYOUT(name) \
    static_assert(sizeof(stand_in::name) == sizeof(::name) && alignof(stand_in::name) == alignof(::name), #name)
#define SAME_NUMBER(name) static_assert(std::is_same_v<stand_in::name, ::name>, #name)

SAME_NUMBER(size_t);
SAME_NUMBER(int32_t);
SAME_NUMBER(uint8_t);
SAME_NUMBER(uint16_t);
SAME_NUMBER(uint32_t);
SAME_NUMBER(uint64_t);
SAME_NUMBER(CFTimeInterval);
SAME_NUMBER(CGFloat);
SAME_NUMBER(kern_return_t);
SAME_NUMBER(task_id_token_t);
SAME_LAYOUT(id);
SAME_LAYOUT(SEL);
SAME_LAYOUT(Class);
SAME_LAYOUT(CGColorSpaceRef);
SAME_LAYOUT(IOSurfaceRef);
SAME_LAYOUT(dispatch_queue_t);
SAME_LAYOUT(dispatch_data_t);
SAME_LAYOUT(CGSize);
static_assert(offsetof(stand_in::CGSize, width) == offsetof(::CGSize, width));
static_assert(offsetof(stand_in::CGSize, height) == offsetof(::CGSize, height));
