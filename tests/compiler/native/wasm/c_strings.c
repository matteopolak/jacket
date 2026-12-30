/* C code linked into a wasm program calls the runtime's C library: each line is one check. */
typedef unsigned long size_t;

void *memchr(const void *s, int c, size_t n);
int memcmp(const void *a, const void *b, size_t n);
int strcmp(const char *a, const char *b);
int strncmp(const char *a, const char *b, size_t n);
char *strcpy(char *to, const char *from);
char *strncpy(char *to, const char *from, size_t n);
char *strcat(char *to, const char *from);
char *strrchr(const char *s, int c);
char *strstr(const char *haystack, const char *needle);
long strtol(const char *s, char **end, int base);
unsigned long strtoul(const char *s, char **end, int base);
void qsort(void *base, size_t count, size_t size, int (*compare)(const void *, const void *));
#include "../../../../tools/native_libs/wasm/cxx/errno.h"
#include "../../../../tools/native_libs/wasm/cxx/math.h"
#include "../../../../tools/native_libs/wasm/cxx/stdio.h"

static int by_value(const void *a, const void *b) {
    int x = *(const int *) a, y = *(const int *) b;
    return (x > y) - (x < y);
}

/* How many of the checks failed; `first` gets the number of the first that did. */
int c_strings_failures(int *first) {
    int failures = 0;
    int n = 0;
#define CHECK(condition) do { n += 1; if (!(condition)) { if (!failures) *first = n; failures += 1; } } while (0)

    const char *text = "font\0face";
    CHECK(memchr(text, 'n', 9) == text + 2);
    CHECK(memchr(text, 'e', 9) == text + 8);
    CHECK(memchr(text, 'z', 9) == 0);
    CHECK(memchr(text, 0x16e, 4) == text + 2); /* compared as unsigned char */
    CHECK(memcmp("glyph", "glyph", 5) == 0);
    CHECK(memcmp("glyph", "glyps", 5) < 0);
    CHECK(memcmp("\xff", "a", 1) > 0); /* unsigned */
    CHECK(memcmp("a", "b", 0) == 0);

    CHECK(strcmp("abc", "abc") == 0);
    CHECK(strcmp("abc", "abd") < 0);
    CHECK(strcmp("abc", "ab") > 0);
    CHECK(strcmp("\xff", "a") > 0); /* unsigned */
    CHECK(strncmp("glyph", "glyphs", 5) == 0);
    CHECK(strncmp("glyph", "glyphs", 6) < 0);
    CHECK(strncmp("a", "b", 0) == 0);

    CHECK(ldexp(0.75, 4) == 12 && ldexp(-3, -1) == -1.5);
    CHECK(ldexp(1, 1023) == 0x1p1023 && ldexp(1, 1024) == HUGE_VAL && ldexp(0x1p-1074, 2097) == 0x1p1023);
    CHECK(ldexp(1, -1074) == 0x1p-1074 && ldexp(1, -1076) == 0 && ldexp(0x1p1023, -2097) == 0x1p-1074);
    CHECK(ldexp(0x1.8p0, -1074) == 0x1p-1073 && ldexp(0x1.4p1, -1074) == 0x1p-1073); /* ties go to even */
    int power;
    CHECK(frexp(12, &power) == 0.75 && power == 4);
    CHECK(frexp(-0x1p-1074, &power) == -0.5 && power == -1073);
    CHECK(frexp(0, &power) == 0 && power == 0);

    char buffer[16];
    CHECK(strcpy(buffer, "cmap") == buffer && strcmp(buffer, "cmap") == 0);
    CHECK(strcat(buffer, " table") == buffer && strcmp(buffer, "cmap table") == 0);
    char padded[6] = { 'x', 'x', 'x', 'x', 'x', 'x' };
    strncpy(padded, "ab", 5);
    CHECK(padded[0] == 'a' && padded[1] == 'b' && padded[2] == 0 && padded[4] == 0 && padded[5] == 'x');
    strncpy(padded, "abcdef", 3);
    CHECK(padded[2] == 'c' && padded[3] == 0);

    CHECK(snprintf(buffer, 16, " %.2f", 12.5) == 6 && strcmp(buffer, " 12.50") == 0);
    CHECK(snprintf(buffer, 16, "%.1f deg", -0.04) == 8 && strcmp(buffer, "-0.0 deg") == 0);
    CHECK(snprintf(buffer, 16, "%f", 9.9999999) == 9 && strcmp(buffer, "10.000000") == 0);
    CHECK(snprintf(buffer, 16, "%.0f", 2.75) == 1 && strcmp(buffer, "3") == 0);
    CHECK(snprintf(buffer, 4, "%.3f", 1.0625) == 5 && strcmp(buffer, "1.0") == 0);

    const char *path = "fonts/sans/regular.ttf";
    CHECK(strrchr(path, '/') == path + 10);
    CHECK(strrchr(path, 0) == path + 22);
    CHECK(strrchr(path, 'z') == 0);
    CHECK(strstr(path, "sans") == path + 6);
    CHECK(strstr(path, "") == path);
    CHECK(strstr(path, "serif") == 0);
    CHECK(strstr("aaab", "aab") != 0);

    char *end;
    CHECK(strtol("  -42px", &end, 10) == -42 && *end == 'p');
    CHECK(strtol("0x1F", &end, 0) == 31 && *end == 0);
    CHECK(strtol("0x1F", &end, 16) == 31);
    CHECK(strtol("017", &end, 0) == 15);
    CHECK(strtol("z", &end, 36) == 35);
    CHECK(strtol("+7", &end, 10) == 7);
    const char *none = "  px";
    CHECK(strtol(none, &end, 10) == 0 && end == none);
    errno = 0;
    CHECK(strtol("1", &end, 1) == 0 && errno == EINVAL);
    CHECK(strtol("0x", &end, 16) == 0 && *end == 'x'); /* "0", then not a hex prefix */
    errno = 0;
    long big = strtol("99999999999999999999", &end, 10);
    CHECK(big == (long) (~0ul >> 1) && errno == ERANGE);
    errno = 0;
    long small = strtol("-99999999999999999999", &end, 10);
    CHECK(small == -(long) (~0ul >> 1) - 1 && errno == ERANGE && *end == 0);

    CHECK(strtoul(" 0x1Fz", &end, 0) == 31 && *end == 'z');
    CHECK(strtoul("-1", &end, 10) == ~0ul && *end == 0);
    CHECK(strtoul(none, &end, 10) == 0 && end == none);
    errno = 0;
    CHECK(strtoul(sizeof(long) == 4 ? "4294967295" : "18446744073709551615", &end, 10) == ~0ul && errno == 0);
    CHECK(strtoul(sizeof(long) == 4 ? "4294967296" : "18446744073709551616", &end, 10) == ~0ul && errno == ERANGE);
    errno = 0;
    CHECK(strtoul("-99999999999999999999", &end, 10) == ~0ul && errno == ERANGE && *end == 0);

    int values[9] = { 5, -1, 9, 3, 3, 0, 12, -7, 8 };
    qsort(values, 9, sizeof(int), by_value);
    int sorted = 1;
    for (int i = 1; i < 9; i += 1) if (values[i - 1] > values[i]) sorted = 0;
    CHECK(sorted && values[0] == -7 && values[8] == 12);
    qsort(values, 0, sizeof(int), by_value);
    qsort(values, 1, sizeof(int), by_value);
    CHECK(values[0] == -7);

    return failures;
}
