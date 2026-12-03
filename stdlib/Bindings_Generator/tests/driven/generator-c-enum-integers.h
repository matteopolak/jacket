typedef enum {
    FLAG_A = 0x1,
    FLAG_B = 0x2,
    FLAG_BOTH = FLAG_A | FLAG_B
} Flags;

typedef unsigned int Uint32;

int make_thing(Uint32 flags);
int make_flagged(Flags flags);
