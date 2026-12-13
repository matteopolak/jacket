#include <stdarg.h>
void say(const char *fmt, ...) __attribute__((format(printf, 1, 2)));
int label(int id, const char *fmt, ...) __attribute__((format(printf, 2, 3)));
void say_list(const char *fmt, va_list args) __attribute__((format(printf, 1, 0)));
int pick(int count, ...);
int scan(const char *text, const char *fmt, ...) __attribute__((format(scanf, 2, 3)));
