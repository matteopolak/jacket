/* <setjmp.h>: Clang turns the two into WebAssembly exceptions (../sjlj.c, which the library is built with). */
#ifndef JAI_WASM_SETJMP_H
#define JAI_WASM_SETJMP_H
#ifdef __cplusplus
extern "C" {
#endif
typedef unsigned long long jmp_buf[8];
int setjmp(jmp_buf env);
void longjmp(jmp_buf env, int value) __attribute__((noreturn));
#ifdef __cplusplus
}
#endif
#endif
