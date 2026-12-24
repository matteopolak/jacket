// The types the OpenGL headers take from the C library, `windows.h` and Xlib, for reading them on any machine.
// Nothing here is bound: `Windows` and `X11` have the systems'.
#pragma once

typedef __INT8_TYPE__ int8_t;
typedef __UINT8_TYPE__ uint8_t;
typedef __INT32_TYPE__ int32_t;
typedef __UINT32_TYPE__ uint32_t;
typedef __INT64_TYPE__ int64_t;
typedef __UINT64_TYPE__ uint64_t;
typedef __INTPTR_TYPE__ intptr_t;
typedef __UINTPTR_TYPE__ uintptr_t;

#if defined(_WIN32)
#define WINAPI __stdcall
#define APIENTRY WINAPI
#define VOID void
#define DECLARE_HANDLE(name) \
    struct name##__ {        \
        int unused;          \
    };                       \
    typedef struct name##__ *name

typedef int BOOL;
typedef char CHAR;
typedef unsigned short USHORT;
typedef int INT;
typedef unsigned int UINT;
typedef unsigned long DWORD;
typedef float FLOAT;
typedef int INT32;
typedef long long INT64;
typedef void *LPVOID;
typedef void *HANDLE;

DECLARE_HANDLE(HDC);
DECLARE_HANDLE(HGLRC);

typedef struct tagRECT {
    int left, top, right, bottom;
} RECT;
#elif defined(__linux__)
#define Bool int
#define Status int

typedef unsigned long XID;
typedef XID Colormap;
typedef XID Pixmap;
typedef XID Window;
typedef struct _XDisplay Display;
typedef struct XVisualInfo XVisualInfo;

// From `GL/glx.h`.
typedef struct __GLXcontextRec *GLXContext;
typedef XID GLXDrawable;
typedef XID GLXPixmap;
#endif
