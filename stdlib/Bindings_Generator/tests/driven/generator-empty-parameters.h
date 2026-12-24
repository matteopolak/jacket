int plain();
typedef int (*Handler)();
struct Table { int (*run)(); };
int variadic(const char *format, ...);
