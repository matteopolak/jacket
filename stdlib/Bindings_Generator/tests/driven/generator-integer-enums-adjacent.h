// A run of macros right after an integer typedef, under a prefix its name mentions.
typedef unsigned int ia_init_flags;
#define IA_INIT_TIMER 0x1u
#define IA_INIT_AUDIO 0x2u
#define IA_INIT_VIDEO 0x4u
#define IA_INIT_EVENTS 0x8u
#define IA_INIT_SENSOR 0x10u
#define IA_INIT_EVERYTHING ( \
    IA_INIT_TIMER | IA_INIT_AUDIO | \
    IA_INIT_VIDEO | IA_INIT_EVENTS | IA_INIT_SENSOR)

struct ia_state { ia_init_flags flags; };

// A run after a typedef whose name does not mention its prefix is reported, not guessed.
typedef int ia_count;
#define IA_LIMIT_A 1
#define IA_LIMIT_B 2
#define IA_LIMIT_C 3

// Two macros are not enough.
typedef int ia_pair;
#define IA_PAIR_A 1
#define IA_PAIR_B 2

// Macros that do not follow the typedef at once belong to no typedef.
typedef int ia_apart;
int ia_between(void);
#define IA_FAR_A 1
#define IA_FAR_B 2
#define IA_FAR_C 3
