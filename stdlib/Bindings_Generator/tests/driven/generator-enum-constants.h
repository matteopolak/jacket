typedef enum {
    EC_FLAG_NONE = 0,
    EC_FLAG_A = 0x1,
    EC_FLAG_B = 0x2,
    EC_FLAG_C = 0x4,
    EC_FLAG_D = 0x8,
    EC_FLAG_BOTH = 0x3
} ec_flags;

typedef enum { EC_WIN_FULL = 0x1, EC_WIN_GL = 0x2, EC_WIN_SHOWN = 0x4, EC_WIN_HIDDEN = 0x8, EC_WIN_DESKTOP = 0x1001 } ec_win_flags;

enum ec_mode { EC_MODE_FAST = 1, EC_MODE_SLOW = 2 };

#define EC_FLAG_C 4

struct ec_box { ec_flags flags; enum ec_mode mode; };
