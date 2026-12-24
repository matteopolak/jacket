// Each parameter is wider here than in the Jai declaration, so these read the bits the caller's
// C ABI has to fill: by the sign for a signed type, with zeros for an unsigned one.
#include <stdarg.h>

int read_u8(int x) { return x; }
int read_s8(int x) { return x; }
int read_u16(int x) { return x; }
int read_s16(int x) { return x; }
int read_bool(int x) { return x; }

int sum_varargs(int count, ...) {
    va_list args;
    va_start(args, count);
    int sum = 0;
    for (int i = 0; i < count; i++) sum += va_arg(args, int);
    va_end(args);
    return sum;
}

// A narrow result: Apple's C ABI has the callee fill the register, the System V one the caller.
int call_u8(unsigned char (*f)(int), int x) { return f(x); }
int call_s8(signed char (*f)(int), int x) { return f(x); }
