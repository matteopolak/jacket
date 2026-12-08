#define SM_INIT_NONE 0
#define SM_INIT_A 0x1u
#define SM_INIT_B 0x2u
#define SM_INIT_C 0x4u
#define SM_INIT_D 0x8u
#define SM_INIT_ALL (SM_INIT_A | SM_INIT_B | SM_INIT_C | SM_INIT_D)
#define SM_INIT_HUGE 0x100000000u
#define SM_OTHER 9

typedef unsigned int sm_word;

int sm_init(sm_word flags);
