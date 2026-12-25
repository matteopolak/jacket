// The types Xlib's headers take from the C library, for reading them on any machine.
// Nothing here is bound: `POSIX` has the types.
#pragma once

typedef __SIZE_TYPE__ size_t;
typedef __INT32_TYPE__ int32_t;
typedef __INT64_TYPE__ int64_t;
typedef __UINT32_TYPE__ uint32_t;
typedef __UINT64_TYPE__ uint64_t;
typedef __INT32_TYPE__ wchar_t;

struct timeval;

#define NULL ((void *)0)
