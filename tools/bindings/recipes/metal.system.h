// The declarations metal-cpp takes from the C++ library and from the headers of Apple's SDK, for
// reading metal-cpp on a machine that has neither. Nothing here is bound: the module names these
// types itself, in the recipe's preamble.
#pragma once

using size_t = decltype(sizeof(0));

using int32_t = int;
using uint8_t = unsigned char;
using uint16_t = unsigned short;
using uint32_t = unsigned int;
using uint64_t = unsigned long long;

// metal-cpp names Foundation's constants after Metal when the SDK is older than these.
#define __MAC_15_0 150000
#define __MAC_26_0 260000

#define INTPTR_MAX __INTPTR_MAX__
#define INTPTR_MIN (-__INTPTR_MAX__ - 1)
#define UINTPTR_MAX __UINTPTR_MAX__
#define INFINITY __builtin_inff()

namespace std
{
using ::size_t;
using ::uint64_t;
using intptr_t = __INTPTR_TYPE__;
using uintptr_t = __UINTPTR_TYPE__;
using nullptr_t = decltype(nullptr);

template <class T, T Value>
struct integral_constant
{
    static constexpr T value = Value;
    constexpr operator T() const { return Value; }
    constexpr T operator()() const { return Value; }
};

template <class T>
struct is_void : integral_constant<bool, __is_void(T)>
{
};

template <class T>
struct is_floating_point : integral_constant<bool, __is_floating_point(T)>
{
};

template <class T>
struct is_class : integral_constant<bool, __is_class(T)>
{
};

template <class T>
inline constexpr bool is_class_v = __is_class(T);

template <class From, class To>
inline constexpr bool is_convertible_v = __is_convertible(From, To);

template <bool Condition, class T = void>
struct enable_if
{
};

template <class T>
struct enable_if<true, T>
{
    using type = T;
};

template <bool Condition, class T = void>
using enable_if_t = typename enable_if<Condition, T>::type;

template <class T>
struct hash;

template <class Signature>
class function;

template <class Result, class... Arguments>
class function<Result(Arguments...)>
{
public:
    function();
    template <class Callable>
    function(Callable);
    Result operator()(Arguments...) const;
    explicit operator bool() const;
};
}

extern "C"
{
using Class = struct objc_class*;

struct objc_object
{
    Class isa;
};

using id = objc_object*;
using SEL = struct objc_selector*;

Class objc_lookUpClass(const char* name);
struct Protocol* objc_getProtocol(const char* name);
SEL sel_registerName(const char* name);
void objc_msgSend(void);
void objc_msgSend_fpret(void);
void objc_msgSend_stret(void);

#define RTLD_DEFAULT ((void*)-2)
void* dlsym(void* handle, const char* symbol);

using CFTimeInterval = double;
using CGFloat = double;

struct CGSize
{
    CGFloat width;
    CGFloat height;
};

using CGColorSpaceRef = struct CGColorSpace*;
using IOSurfaceRef = struct __IOSurface*;
using dispatch_queue_t = struct dispatch_queue_s*;
using dispatch_data_t = struct dispatch_data_s*;
using kern_return_t = int;
using task_id_token_t = unsigned int;
}
