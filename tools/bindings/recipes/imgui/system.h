// What `imgui.h` takes from the C library, for reading it on any machine. Nothing here is bound.
#pragma once

#define NULL __null
#define FLT_MIN __FLT_MIN__
#define FLT_MAX __FLT_MAX__

typedef __SIZE_TYPE__ size_t;
typedef __PTRDIFF_TYPE__ ptrdiff_t;
typedef __builtin_va_list va_list;

// The header's inline members call these.
#define assert(expression) ((void)0)

extern "C" {
void *memset(void *, int, size_t);
void *memmove(void *, const void *, size_t);
void *memcpy(void *, const void *, size_t);
size_t strlen(const char *);
char *strchr(const char *, int);
char *strcpy(char *, const char *);
int strcmp(const char *, const char *);
int memcmp(const void *, const void *, size_t);
}
