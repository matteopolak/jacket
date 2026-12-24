/* protobuf's API is C++ templates and classes, which the module does not bind: it is the library that
   other recipes link. This is what a Jai program can ask it. */
#ifndef JACKET_PROTOBUF_LITE_H
#define JACKET_PROTOBUF_LITE_H

#ifdef __cplusplus
extern "C" {
#endif

/* The version of the library, as GOOGLE_PROTOBUF_VERSION writes it: 3021012 is 21.12. */
int protobuf_lite_version(void);

#ifdef __cplusplus
}
#endif

#endif
