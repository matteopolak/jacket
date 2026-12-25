// The signature reader of the Check helper library (signatures.cpp), which `Check` calls through the bindings generated
// from this header. A record of a `developer_check_signature` lives until the next call on the same thread.
#ifndef JAI_DEVELOPER_CHECK_H
#define JAI_DEVELOPER_CHECK_H
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#ifdef _WIN32
#define DEVELOPER_CHECK_API __declspec(dllexport)
#else
#define DEVELOPER_CHECK_API
#endif

typedef enum developer_check_kind {
  DEVELOPER_CHECK_VOID,
  DEVELOPER_CHECK_BOOL,
  DEVELOPER_CHECK_SIGNED,
  DEVELOPER_CHECK_UNSIGNED,
  DEVELOPER_CHECK_FLOAT,
  DEVELOPER_CHECK_POINTER,
  DEVELOPER_CHECK_NAMED,
  DEVELOPER_CHECK_FIXED_ARRAY,
  DEVELOPER_CHECK_PROCEDURE,
  // Plain `char` or `wchar_t`, an integer of `bytes` bytes of either signedness in Jai: bindings write `u8` for C text.
  DEVELOPER_CHECK_CHAR,
  // `...` when `bytes` is -1, a `long double` of `bytes` bytes when positive, else a type the reader does not compare.
  DEVELOPER_CHECK_OTHER = 99
} developer_check_kind;

typedef struct developer_check_type {
  developer_check_kind kind;
  int32_t bytes;
  struct developer_check_type *child;
  const char *name;
  int64_t extent;
  struct developer_check_type **arguments;
  int64_t argument_count;
} developer_check_type;

typedef struct developer_check_signature {
  developer_check_type *result;
  developer_check_type **arguments;
  int64_t argument_count;
  int64_t used_bytes;
  int32_t status;
  const char *error;
} developer_check_signature;

DEVELOPER_CHECK_API const developer_check_signature *developer_check_parse(const char *name, int64_t count,
                                                                           int32_t windows, int32_t long_bytes);
#ifdef __cplusplus
}
#endif
#endif
