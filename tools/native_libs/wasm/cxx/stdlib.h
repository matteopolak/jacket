/* The <stdlib.h> functions jaic's wasm runtime defines (stdlib/internal/wasi-runtime). */
#ifndef JAI_WASM_STDLIB_H
#define JAI_WASM_STDLIB_H
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
void *malloc(size_t size);
void *calloc(size_t count, size_t size);
void *realloc(void *memory, size_t size);
void free(void *memory);
void qsort(void *base, size_t count, size_t size, int (*compare)(const void *, const void *));
long strtol(const char *text, char **end, int base);
unsigned long strtoul(const char *text, char **end, int base);
char *getenv(const char *name);
void abort(void);
static inline int atoi(const char *text) { return (int) strtol(text, 0, 10); }
static inline int abs(int n) { return n < 0 ? -n : n; }
static inline long labs(long n) { return n < 0 ? -n : n; }
#ifdef __cplusplus
}
#endif
#define alloca(size) __builtin_alloca(size)
#endif
