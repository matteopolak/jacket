#include <registers.h>

struct plain { int value; struct wide_registers *saved; };

#ifdef USE_WIDE
struct wide_user { __uint128_t value; };
#endif
