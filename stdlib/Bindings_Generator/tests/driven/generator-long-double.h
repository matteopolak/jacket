// A `long double` as storage in records: the C compiler's sizes and offsets are written beside each as
// enum values, for the bindings' own layout to be held to.
typedef union Buffer { long double n; char b[8]; } Buffer;
typedef struct Member { char c; long double value; char after; } Member;
typedef struct Values { const long double values[3]; int count; long double *next; } Values;

enum {
    BUFFER_SIZE = sizeof(Buffer), BUFFER_ALIGN = _Alignof(Buffer),
    MEMBER_SIZE = sizeof(Member), MEMBER_VALUE = __builtin_offsetof(Member, value), MEMBER_AFTER = __builtin_offsetof(Member, after),
    VALUES_SIZE = sizeof(Values), VALUES_COUNT = __builtin_offsetof(Values, count), VALUES_NEXT = __builtin_offsetof(Values, next),
};
