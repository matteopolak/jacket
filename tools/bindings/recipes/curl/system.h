// The types and constants libcurl's headers take from the C library, for reading them on a machine that has another one.
// Nothing here is bound: the module names these types itself, in the recipe.
#pragma once

typedef __SIZE_TYPE__ size_t;
typedef __builtin_va_list va_list;
typedef struct FILE FILE;
// 64 bits on 32-bit systems too, as the standard library has it.
typedef __INT64_TYPE__ time_t;

#define INT_MAX __INT_MAX__
#define LONG_MAX __LONG_MAX__

#ifdef _WIN32
#define PRId64 "lld"
#define PRIu64 "llu"

typedef __UINTPTR_TYPE__ SOCKET;
typedef int socklen_t;
#define INVALID_SOCKET (SOCKET)(~0)
#else
#if __LONG_MAX__ > __INT_MAX__
#define PRId64 "ld"
#define PRIu64 "lu"
#else
#define PRId64 "lld"
#define PRIu64 "llu"
#endif

typedef __PTRDIFF_TYPE__ ssize_t;
typedef unsigned int socklen_t;
#endif

typedef struct fd_set fd_set;

struct sockaddr
{
#ifdef __APPLE__
    unsigned char sa_len;
    unsigned char sa_family;
#else
    unsigned short sa_family;
#endif
    char sa_data[14];
};
