/*
 * FreeType's standard library header for wasm builds (FT_CONFIG_STANDARD_LIBRARY_H).
 *
 * A wasm build has no C library headers. The functions declared here are defined by jaic's wasm
 * runtime (stdlib/internal/wasi-runtime), which every wasm program links. Fonts load from memory,
 * so the stdio calls are not used (FT_CONFIG_OPTION_DISABLE_STREAM_SUPPORT).
 *
 * setjmp and longjmp are lowered by clang's wasm SjLj support (-mllvm -wasm-enable-sjlj) into
 * calls to __wasm_setjmp, __wasm_setjmp_test and __wasm_longjmp, which sjlj.c beside this file
 * defines and the build adds to the library. A jmp_buf needs four words; eight are declared.
 */

#ifndef FTSTDLIB_H_
#define FTSTDLIB_H_

#include <stddef.h>
#include <limits.h>
#include <stdarg.h>

#define ft_ptrdiff_t ptrdiff_t

#define FT_CHAR_BIT CHAR_BIT
#define FT_USHORT_MAX USHRT_MAX
#define FT_INT_MAX INT_MAX
#define FT_INT_MIN INT_MIN
#define FT_UINT_MAX UINT_MAX
#define FT_LONG_MIN LONG_MIN
#define FT_LONG_MAX LONG_MAX
#define FT_ULONG_MAX ULONG_MAX
#define FT_LLONG_MAX LLONG_MAX
#define FT_LLONG_MIN LLONG_MIN
#define FT_ULLONG_MAX ULLONG_MAX

void *memchr(const void *s, int c, size_t n);
int memcmp(const void *a, const void *b, size_t n);
void *memcpy(void *to, const void *from, size_t n);
void *memmove(void *to, const void *from, size_t n);
void *memset(void *s, int c, size_t n);
char *strcat(char *to, const char *from);
int strcmp(const char *a, const char *b);
char *strcpy(char *to, const char *from);
size_t strlen(const char *s);
int strncmp(const char *a, const char *b, size_t n);
char *strncpy(char *to, const char *from, size_t n);
char *strrchr(const char *s, int c);
char *strstr(const char *haystack, const char *needle);

#define ft_memchr memchr
#define ft_memcmp memcmp
#define ft_memcpy memcpy
#define ft_memmove memmove
#define ft_memset memset
#define ft_strcat strcat
#define ft_strcmp strcmp
#define ft_strcpy strcpy
#define ft_strlen strlen
#define ft_strncmp strncmp
#define ft_strncpy strncpy
#define ft_strrchr strrchr
#define ft_strstr strstr

/* Declared for the stream code FreeType compiles out; nothing calls them. */
typedef struct FT_Wasm_File_ FT_Wasm_File;
#define FT_FILE FT_Wasm_File

int snprintf(char *to, size_t n, const char *format, ...);
#define ft_snprintf snprintf

void qsort(void *base, size_t count, size_t size, int (*compare)(const void *, const void *));
#define ft_qsort qsort

void *calloc(size_t count, size_t size);
void free(void *p);
void *malloc(size_t size);
void *realloc(void *p, size_t size);
#define ft_scalloc calloc
#define ft_sfree free
#define ft_smalloc malloc
#define ft_srealloc realloc

long strtol(const char *s, char **end, int base);
char *getenv(const char *name);
#define ft_strtol strtol
#define ft_getenv getenv

typedef unsigned long long ft_wasm_jmp_buf[8];
int setjmp(ft_wasm_jmp_buf env);
void longjmp(ft_wasm_jmp_buf env, int value) __attribute__((noreturn));
#define ft_jmp_buf ft_wasm_jmp_buf
#define ft_longjmp longjmp
#define ft_setjmp(b) setjmp(*(ft_jmp_buf *)&(b))

#endif
