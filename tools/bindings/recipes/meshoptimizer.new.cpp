// The C++ allocation functions that meshoptimizer's default allocator names.
#include <stdlib.h>

void *operator new(size_t size) { return malloc(size); }
void operator delete(void *pointer) noexcept { free(pointer); }
