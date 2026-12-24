// The types Vulkan's headers take from the C library and from Windows, for reading them on a machine that has neither.
// Nothing here is bound: `Windows` has the types of Windows.
#pragma once

typedef __SIZE_TYPE__ size_t;
typedef __INT8_TYPE__ int8_t;
typedef __INT16_TYPE__ int16_t;
typedef __INT32_TYPE__ int32_t;
typedef __INT64_TYPE__ int64_t;
typedef __UINT8_TYPE__ uint8_t;
typedef __UINT16_TYPE__ uint16_t;
typedef __UINT32_TYPE__ uint32_t;
typedef __UINT64_TYPE__ uint64_t;
typedef __UINTPTR_TYPE__ uintptr_t;

#ifdef _WIN32
typedef unsigned long DWORD;
typedef void *HANDLE;
typedef const __WCHAR_TYPE__ *LPCWSTR;
typedef struct HINSTANCE__ *HINSTANCE;
typedef struct HMONITOR__ *HMONITOR;
typedef struct HWND__ *HWND;
typedef struct SECURITY_ATTRIBUTES SECURITY_ATTRIBUTES;
#endif
