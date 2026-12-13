// A typedef `<x>id_t` stands for the macros `X_*`, and wins them from `<x>_t`, which counts ticks.
typedef int clockid_t;
typedef long clock_t;

// An unsigned type of CamelCase words ending in `Flags` stands for `NM_WINDOW_*`.
typedef unsigned int NmWindowFlags;

// Two typedefs that both stand for `XY_THING_*`: the macros are nobody's.
typedef int XyThingFlags;
typedef int Xy_Thing_Flag;

// A name that only names a thing has no values of its own, whatever macros share its words.
typedef long nm_time_t;

// A single library word is no kind of value.
typedef int SoloFlags;

struct nm_state {
    clockid_t clock;
    clock_t ticks;
    NmWindowFlags window;
    Xy_Thing_Flag thing;
    nm_time_t time;
    SoloFlags solo;
};

#define CLOCK_REALTIME 0
#define CLOCK_MONOTONIC 1
#define CLOCK_PROCESS 2
#define CLOCK_BIG 0x100000000
#define CLOCKS_PER_SEC 1000000

#define NM_WINDOW_SHOWN 0x1u
#define NM_WINDOW_HIDDEN 0x2u
#define NM_WINDOW_RESIZABLE 0x4u
#define NM_WINDOW_BORDERLESS 0x8u
#define NM_WINDOW_MINIMIZED 0x10u

#define XY_THING_A 1
#define XY_THING_B 2
#define XY_THING_C 3

#define NM_TIME_UTC 1
#define NM_TIME_OK 2
#define NM_TIME_ERROR 3

#define SOLO_A 1
#define SOLO_B 2
#define SOLO_C 3
