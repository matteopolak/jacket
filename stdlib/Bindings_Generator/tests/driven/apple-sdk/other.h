#include "Example.sdk/usr/include/sdk.h"

// Kept before a macro
#define OTHER_LIMIT 12
#define OTHER_VERSION 7 // Kept after a macro
#define OTHER_MASK (1 /* Kept inside a macro */ << 3)
typedef unsigned int OTHER_Count;
#define OTHER_SMALL /* Kept before a cast */ ((OTHER_Count)(OTHER_LIMIT - 4))

// Kept before a record
typedef struct OTHER_Point {
    // Kept before a member
    int x;
    int y; // Kept after a member
    unsigned bits : 3; // Kept after a bit field
} OTHER_Point;

/* Kept before an enum */
enum OTHER_Mode {
    OTHER_MODE_OFF, // Kept after a value
    /* Kept before a value */
    OTHER_MODE_ON,
};

/** Kept before a function */
int OTHER_open(int mode /**< Kept after a parameter */);
