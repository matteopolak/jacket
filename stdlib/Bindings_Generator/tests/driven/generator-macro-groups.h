#define AI_PASSIVE 0x0001
#define AI_CANONNAME 0x0002
#define AI_NUMERICHOST 0x0004
#define AI_V4MAPPED 0x0008
#define AI_ALL (AI_PASSIVE | AI_CANONNAME)

#define MODE_OFF 0
#define MODE_SLOW 1
#define MODE_FAST 2
#define MODE_TURBO 3
#define MODE_MAX MODE_TURBO

#define NET_CLASSA 0xff000000
#define NET_CLASSB 0xffff0000
#define NET_CLASSC 0xffffff00

#define TURN_LEFT 1
#define TURN_RIGHT 2
#define TURN_BACK (1 << 2 + 1)

#define LONE_VALUE 7
#define TWO_A 1
#define TWO_B 2
#define NO_DATA 4
#define NO_ADDRESS 5
#define NO_RECOVERY 3
#define _HIDDEN_A 1
#define _HIDDEN_B 2
#define _HIDDEN_C 4

enum Level { LEVEL_A = 1, LEVEL_B = 2, LEVEL_C = 4, LEVEL_D = 8 };
enum Step { STEP_A, STEP_B, STEP_C, STEP_D };
