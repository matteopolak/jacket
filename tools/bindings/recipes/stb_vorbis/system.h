// The types the header takes from the C library, for reading it on any machine.
// Nothing here is bound: only pointers to the stream cross the API, and the integers are Jai's own.
#pragma once

typedef __UINT8_TYPE__ uint8_t;
typedef __INT16_TYPE__ int16_t;
typedef __UINT16_TYPE__ uint16_t;
typedef __INT32_TYPE__ int32_t;
typedef __UINT32_TYPE__ uint32_t;
typedef __INT64_TYPE__ int64_t;
typedef __UINT64_TYPE__ uint64_t;
typedef struct _FILE FILE;
