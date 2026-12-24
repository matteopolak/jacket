/* <errno.h>: the error number jaic's wasm runtime keeps (`__errno_location`). */
#ifndef JAI_WASM_ERRNO_H
#define JAI_WASM_ERRNO_H
#ifdef __cplusplus
extern "C" {
#endif
int *__errno_location(void);
#ifdef __cplusplus
}
#endif
#define errno (*__errno_location())
#define EINVAL 22
#define ERANGE 34
#endif
