/* The version: major * 1000 + minor */
#define VALUE_VERSION 1030

#define VALUE_LIMIT 12 /* the largest count */

enum value_mode {
    /* Each part kept apart */
    VALUE_MODE_SEPARATE,
    /* Parts shared */
    VALUE_MODE_SHARED,

    VALUE_MODE_CLAMPED, /* clamped to zero */
    VALUE_MODE_LAST,

    /* Kept for old callers */
    VALUE_MODE_OLD_SEPARATE = 0,
    VALUE_MODE_OLD_SHARED = 1
};

struct value_record {
    int size; //          // bytes in the record
};
