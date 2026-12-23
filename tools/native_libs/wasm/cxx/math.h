/* The <math.h> functions jaic's wasm runtime defines, the classification macros as Clang builtins,
 * and `hypot`, `sincos`, `ldexp` and `frexp`, which the runtime does not define. */
#ifndef JAI_WASM_MATH_H
#define JAI_WASM_MATH_H
#ifdef __cplusplus
extern "C" {
#endif
double acos(double x); float acosf(float x);
double asin(double x); float asinf(float x);
double atan(double x); float atanf(float x);
double atan2(double y, double x); float atan2f(float y, float x);
double ceil(double x); float ceilf(float x);
double copysign(double x, double y); float copysignf(float x, float y);
double cos(double x); float cosf(float x);
double exp(double x); float expf(float x);
double exp2(double x); float exp2f(float x);
double fabs(double x); float fabsf(float x);
double floor(double x); float floorf(float x);
double fma(double x, double y, double z); float fmaf(float x, float y, float z);
double fmax(double x, double y); float fmaxf(float x, float y);
double fmin(double x, double y); float fminf(float x, float y);
double fmod(double x, double y); float fmodf(float x, float y);
double log(double x); float logf(float x);
double log10(double x); float log10f(float x);
double log2(double x); float log2f(float x);
double pow(double x, double y); float powf(float x, float y);
double round(double x); float roundf(float x);
double sin(double x); float sinf(float x);
double sqrt(double x); float sqrtf(float x);
double tan(double x); float tanf(float x);
double trunc(double x); float truncf(float x);
static inline double hypot(double x, double y) { return sqrt(x * x + y * y); }
static inline float hypotf(float x, float y) { return sqrtf(x * x + y * y); }
static inline void sincos(double x, double *s, double *c) { *s = sin(x); *c = cos(x); }
static inline void sincosf(float x, float *s, float *c) { *s = sinf(x); *c = cosf(x); }
/* `x` times 2 to the `n`. A step down leaves 53 bits above the smallest normal number, so only the last one rounds. */
static inline double ldexp(double x, int n) {
    union { unsigned long long bits; double value; } power;
    if (n > 3000) n = 3000;
    if (n < -3000) n = -3000;
    for (; n > 1023; n -= 1023) x *= 0x1p1023;
    for (; n < -1022; n += 969) x *= 0x1p-969;
    power.bits = (unsigned long long) (1023 + n) << 52;
    return x * power.value;
}
static inline float ldexpf(float x, int n) { return (float) ldexp(x, n); }
/* The fraction of `x`, from a half to below one, and the power of 2 it is multiplied by. */
static inline double frexp(double x, int *n) {
    union { double value; unsigned long long bits; } parts;
    *n = 0;
    if (x == 0 || !__builtin_isfinite(x)) return x;
    if (fabs(x) < 0x1p-1022) { x *= 0x1p54; *n = -54; }
    parts.value = x;
    *n += (int) (parts.bits >> 52 & 2047) - 1022;
    parts.bits = (parts.bits & ~(2047ull << 52)) | 1022ull << 52;
    return parts.value;
}
#ifdef __cplusplus
}
#endif
#define NAN __builtin_nanf("")
#define INFINITY __builtin_inff()
#define HUGE_VAL __builtin_huge_val()
#define HUGE_VALF __builtin_huge_valf()
#ifndef __cplusplus
#define isnan(x) __builtin_isnan(x)
#define isinf(x) __builtin_isinf(x)
#define isfinite(x) __builtin_isfinite(x)
#define signbit(x) __builtin_signbit(x)
#endif
#endif
