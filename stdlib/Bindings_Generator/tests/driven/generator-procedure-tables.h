#ifndef __demo_h_
#define __demo_h_ 1

typedef float DMfloat;
typedef struct DMsync DMsync;

/* Every library exports it. */
void dmClear(DMfloat value);

/* As in the library's old header, which has all of a version that a later section would declare. */
#define DM_VERSION_1_5 1
void dmFinish(int unit, float *value);

#ifndef DM_VERSION_1_5
#define DM_VERSION_1_5 1
void dmFinish (int unit,
               float *value);
#endif

#ifdef DM_OTHER_SYSTEM
#ifndef DM_ELSEWHERE
#define DM_ELSEWHERE 1
#endif
#endif

/* Declared outside a section, but looked up. */
void dmActive(int unit);
typedef void (*PFNDMACTIVEPROC)(int unit);

#ifndef DM_VERSION_2_0
#define DM_VERSION_2_0 1
#define DM_SYNC 0x10
typedef DMsync *(*PFNDMMAKESYNCPROC)(DMfloat first, int second);
#ifdef DM_PROTOTYPES
// Makes a sync object.
DMsync *dmMakeSync(DMfloat first, int second);
#endif
#endif /* DM_VERSION_2_0 */

#ifndef DM_EXT_label
#define DM_EXT_label 1
void dmLabelEXT(const char *text);
#endif

/* A second time, as two headers of one library can. */
#ifndef DM_EXT_label
#define DM_EXT_label 1
void dmLabelEXT(const char *text);
#endif

#ifndef DM_ARB_flag_only
#define DM_ARB_flag_only 1
#endif

#ifndef DM_PLAIN
/* With DM_EXT_label, dmMakeSync labels a DMsync. */
#define DM_PLAIN 7
#endif

#endif
