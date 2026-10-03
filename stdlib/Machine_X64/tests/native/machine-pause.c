/* The C compiler intrinsic, used as an independent reference. */
#include <emmintrin.h>

int main(void) {
    for (int i = 0; i < 256; ++i)
        _mm_pause();
    return 0;
}
