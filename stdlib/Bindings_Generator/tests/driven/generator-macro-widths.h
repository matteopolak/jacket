#include <stdint.h>

#define ONE 1U
#define FIRST 3
#define LAST 9

#define HALF_WORD ((uint64_t)-1 >> 1)
#define HALF_SUFFIX (-1U / 2)
#define CAST_DIVIDED ((uint32_t)-1 / 2)
#define PROMOTED ((uint16_t)-1 + 1)
#define SHIFTED_BYTE ((uint8_t)1 << 8)
#define NAMED ((0 - ONE) / 2)
#define COMPARED (ONE - 2 > 0)
#define WRAPPED (0xffffffffU + 1)
#define SHIFTED_OUT ((ONE << 31 << 1) + 3)
#define REMAINDER (-1U % 10)

#define KEPT_BYTE ((uint8_t)3 | 4)
#define KEPT_WIDE ((uint64_t)1 << 40)
#define KEPT_NAMES (LAST - FIRST + 1)
#define LARGEST_BYTE ((uint8_t)~((uint8_t)0))
#define LARGEST_U64 ((uint64_t)~((uint64_t)0))
#define LARGEST_S64 ((int64_t)(LARGEST_U64 >> 1))
#define SMALLEST_S64 ((int64_t)~LARGEST_S64)
#define KEPT_NAME WRAPPED
#define KEPT_FLAG (1 << 31)
#define KEPT_FLAGS (1 << 31 | 1)
#define SIGN_SHIFTED (1 << 31 >> 31)
#define KEPT_UNSIGNED (ONE << 4)

_Static_assert(HALF_WORD == 9223372036854775807, "");
_Static_assert(HALF_SUFFIX == 2147483647, "");
_Static_assert(CAST_DIVIDED == 2147483647, "");
_Static_assert(PROMOTED == 65536, "");
_Static_assert(SHIFTED_BYTE == 256, "");
_Static_assert(NAMED == 2147483647, "");
_Static_assert(COMPARED == 1, "");
_Static_assert(WRAPPED == 0, "");
_Static_assert(SHIFTED_OUT == 3, "");
_Static_assert(REMAINDER == 5, "");
_Static_assert(SIGN_SHIFTED == -1, "");
