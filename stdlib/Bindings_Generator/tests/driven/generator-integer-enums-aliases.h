// A C enum whose enumerators macros name again, without their leading underscores.
typedef enum { _AL_REAL = 0, _AL_MONO = 6, _AL_RAW = 4, _AL_HIDDEN = 9 } al_clock_t;

#define AL_REAL _AL_REAL
#define AL_MONO _AL_MONO
#define AL_RAW _AL_RAW
// Names an enumerator under another name: not an alias of it.
#define AL_ELSEWHERE _AL_HIDDEN
// Not an enumerator.
#define AL_SEVEN 7

struct al_state {
    al_clock_t clock;
};
