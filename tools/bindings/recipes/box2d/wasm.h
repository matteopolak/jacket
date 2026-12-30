// What Box2D's sources need of a C library that jaic's WebAssembly runtime does not have. Included before every one of
// them there, and nowhere else.
#pragma once
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>

#include "box2d/constants.h"

// There are no threads. Without them Box2D runs a worker's loop in place of starting its thread, and never returns, so
// a world has one worker however many it asks for.
#undef B2_MAX_WORKERS
#define B2_MAX_WORKERS 1

// `malloc` aligns to 16 bytes and Box2D wants 64. The address to free is kept before the block. Box2D frees nothing
// that `aligned_alloc` did not return.
static inline void *b2_wasm_aligned_alloc(size_t alignment, size_t size) {
    char *whole = malloc(size + alignment + sizeof(void *));
    if (!whole) return NULL;
    char *block = (char *) (((size_t) whole + sizeof(void *) + alignment - 1) & ~(alignment - 1));
    ((void **) block)[-1] = whole;
    return block;
}

static inline void b2_wasm_free(void *block) {
    if (block) free(((void **) block)[-1]);
}

#define aligned_alloc b2_wasm_aligned_alloc
#define free b2_wasm_free

// There are no files, so none opens. The recipe leaves out the functions that would open one.
#define fopen(path, mode) ((void) (path), (FILE *) NULL)
#define fclose(file) ((void) (file))
#define fflush(file) ((void) (file))
#define fread(to, size, count, file) ((size_t) 0)
#define fwrite(from, size, count, file) ((size_t) 0)
#define fseek(file, offset, whence) (-1)
#define ftell(file) (-1L)
