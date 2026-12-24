#pragma once
// Theirs before a macro
#define SDK_LIMIT 12
#define SDK_VERSION 7 // Theirs after a macro
#define SDK_MASK (1 /* Theirs inside a macro */ << 3)
typedef unsigned int SDK_Count;
#define SDK_SMALL /* Theirs before a cast */ ((SDK_Count)(SDK_LIMIT - 4))

// Theirs before a record
typedef struct SDK_Point {
    // Theirs before a member
    int x;
    int y; // Theirs after a member
    unsigned bits : 3; // Theirs after a bit field
} SDK_Point;

/* Theirs before an enum */
enum SDK_Mode {
    SDK_MODE_OFF, // Theirs after a value
    /* Theirs before a value */
    SDK_MODE_ON,
};

/** Theirs before a function */
int SDK_open(int mode /**< Theirs after a parameter */);
