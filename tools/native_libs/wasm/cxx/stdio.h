/* <stdio.h> for the freestanding wasm builds: `snprintf` for the conversions HarfBuzz and Box2D format
 * (%d %i %u %x %c %s %g %f and %%, with `h`, `l` and `ll`, and a precision for %f), and no streams: the
 * wasm build writes no diagnostics, so `printf` and `fprintf` write nothing. */
#ifndef JAI_WASM_STDIO_H
#define JAI_WASM_STDIO_H
#include <stdarg.h>
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct FILE FILE;
#define stderr ((FILE *) 0)
#define stdout ((FILE *) 0)

static inline int vfprintf(FILE *file, const char *format, va_list arguments) {
    (void) file; (void) format; (void) arguments;
    return 0;
}

static inline int fprintf(FILE *file, const char *format, ...) {
    (void) file; (void) format;
    return 0;
}

static inline int printf(const char *format, ...) {
    (void) format;
    return 0;
}

/* Appends one character, counting it even when it does not fit. */
static inline void jai_wasm_put(char *out, size_t size, size_t *at, char c) {
    if (*at + 1 < size) out[*at] = c;
    *at += 1;
}

static inline void jai_wasm_put_unsigned(char *out, size_t size, size_t *at, unsigned long long n, unsigned base) {
    char digits[24];
    int count = 0;
    do {
        unsigned digit = (unsigned) (n % base);
        digits[count++] = (char) (digit < 10 ? '0' + digit : 'a' + digit - 10);
        n /= base;
    } while (n);
    while (count) jai_wasm_put(out, size, at, digits[--count]);
}

/* %g: at most six significant digits, without trailing zeros, in plain notation. */
static inline void jai_wasm_put_general(char *out, size_t size, size_t *at, double x) {
    if (x != x) { jai_wasm_put(out, size, at, 'n'); jai_wasm_put(out, size, at, 'a'); jai_wasm_put(out, size, at, 'n'); return; }
    if (x < 0) { jai_wasm_put(out, size, at, '-'); x = -x; }
    if (x > 1e15) { jai_wasm_put(out, size, at, 'i'); jai_wasm_put(out, size, at, 'n'); jai_wasm_put(out, size, at, 'f'); return; }
    int decimals = 5;
    for (double magnitude = x; magnitude >= 10 && decimals > 0; magnitude /= 10) decimals--;
    double scale = 1;
    for (int i = 0; i < decimals; i++) scale *= 10;
    unsigned long long scaled = (unsigned long long) (x * scale + 0.5);
    unsigned long long whole = (unsigned long long) (scaled / (unsigned long long) scale);
    unsigned long long fraction = scaled % (unsigned long long) scale;
    jai_wasm_put_unsigned(out, size, at, whole, 10);
    if (!fraction) return;
    while (fraction % 10 == 0) { fraction /= 10; decimals--; }
    jai_wasm_put(out, size, at, '.');
    char digits[8];
    for (int i = decimals - 1; i >= 0; i--) { digits[i] = (char) ('0' + fraction % 10); fraction /= 10; }
    for (int i = 0; i < decimals; i++) jai_wasm_put(out, size, at, digits[i]);
}

/* %f: `decimals` digits after the point, nine at most. */
static inline void jai_wasm_put_fixed(char *out, size_t size, size_t *at, double x, int decimals) {
    if (x != x) { jai_wasm_put(out, size, at, 'n'); jai_wasm_put(out, size, at, 'a'); jai_wasm_put(out, size, at, 'n'); return; }
    if (__builtin_signbit(x)) { jai_wasm_put(out, size, at, '-'); x = -x; }
    if (x > 1e15) { jai_wasm_put(out, size, at, 'i'); jai_wasm_put(out, size, at, 'n'); jai_wasm_put(out, size, at, 'f'); return; }
    if (decimals > 9) decimals = 9;
    unsigned long long scale = 1;
    for (int i = 0; i < decimals; i++) scale *= 10;
    unsigned long long whole = (unsigned long long) x;
    unsigned long long fraction = (unsigned long long) ((x - (double) whole) * (double) scale + 0.5);
    if (fraction >= scale) { whole++; fraction -= scale; }
    jai_wasm_put_unsigned(out, size, at, whole, 10);
    if (!decimals) return;
    jai_wasm_put(out, size, at, '.');
    while (scale /= 10) jai_wasm_put(out, size, at, (char) ('0' + fraction / scale % 10));
}

static inline int vsnprintf(char *out, size_t size, const char *format, va_list arguments) {
    size_t at = 0;
    for (; *format; format++) {
        if (*format != '%') { jai_wasm_put(out, size, &at, *format); continue; }
        format++;
        while (*format == '-' || (*format >= '0' && *format <= '9')) format++;
        int decimals = -1;
        if (*format == '.') for (decimals = 0, format++; *format >= '0' && *format <= '9'; format++) decimals = decimals * 10 + (*format - '0');
        /* A `short` is passed as an `int`. */
        while (*format == 'h') format++;
        int longs = 0;
        while (*format == 'l') { longs++; format++; }
        /* Only %f has a precision. */
        if (decimals >= 0 && *format != 'f') return -1;
        switch (*format) {
        case 'd': case 'i': {
            long long n = longs == 2 ? va_arg(arguments, long long) : longs ? va_arg(arguments, long) : va_arg(arguments, int);
            if (n < 0) { jai_wasm_put(out, size, &at, '-'); n = -n; }
            jai_wasm_put_unsigned(out, size, &at, (unsigned long long) n, 10);
            break;
        }
        case 'u': case 'x': {
            unsigned long long n = longs == 2 ? va_arg(arguments, unsigned long long) : longs ? va_arg(arguments, unsigned long) : va_arg(arguments, unsigned);
            jai_wasm_put_unsigned(out, size, &at, n, *format == 'x' ? 16 : 10);
            break;
        }
        case 'c': jai_wasm_put(out, size, &at, (char) va_arg(arguments, int)); break;
        case 's': for (const char *s = va_arg(arguments, const char *); *s; s++) jai_wasm_put(out, size, &at, *s); break;
        case 'g': jai_wasm_put_general(out, size, &at, va_arg(arguments, double)); break;
        case 'f': jai_wasm_put_fixed(out, size, &at, va_arg(arguments, double), decimals < 0 ? 6 : decimals); break;
        case '%': jai_wasm_put(out, size, &at, '%'); break;
        default: return -1;
        }
    }
    if (size) out[at < size ? at : size - 1] = 0;
    return (int) at;
}

static inline int snprintf(char *out, size_t size, const char *format, ...) {
    va_list arguments;
    va_start(arguments, format);
    int written = vsnprintf(out, size, format, arguments);
    va_end(arguments);
    return written;
}

static inline int sprintf(char *out, const char *format, ...) {
    va_list arguments;
    va_start(arguments, format);
    int written = vsnprintf(out, (size_t) -1, format, arguments);
    va_end(arguments);
    return written;
}
#ifdef __cplusplus
}
#endif
#endif
