// The types SDL's headers take from the C library, Windows and Xlib, for reading them on any machine.
// Nothing here is bound: `POSIX`, `Windows` and `X11` have the types.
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
typedef __WCHAR_TYPE__ wchar_t;
typedef __builtin_va_list va_list;
typedef struct FILE FILE;

#define NULL ((void *)0)

// `endian.h`, and what Apple's headers say of the system: a Mac, and the oldest macOS the library is built for.
#define __LITTLE_ENDIAN 1234
#define __BIG_ENDIAN 4321
#if __BYTE_ORDER__ == __ORDER_BIG_ENDIAN__
#define __BYTE_ORDER __BIG_ENDIAN
#else
#define __BYTE_ORDER __LITTLE_ENDIAN
#endif
#define TARGET_OS_MAC 1
#define MAC_OS_X_VERSION_MIN_REQUIRED 110000

#ifdef _WIN32
typedef struct HWND__ *HWND;
typedef struct HDC__ *HDC;
typedef struct HINSTANCE__ *HINSTANCE;
typedef unsigned int UINT;
typedef __UINTPTR_TYPE__ WPARAM;
typedef __INTPTR_TYPE__ LPARAM;
#else
typedef struct _XDisplay Display;
typedef unsigned long Window;
typedef union _XEvent {
    int type;
    long pad[24];
} XEvent;
#endif

#ifdef __APPLE__
// Called by an inline helper.
void memset_pattern4(void *memory, const void *pattern, size_t size);
#endif
