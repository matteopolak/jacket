#define FAILED_MAPPING ((void *)-1)
#define NO_HANDLER ((void (*)(int))0)
#define BAD_HANDLER ((void (*)(int))-1)
typedef struct Handle__ *Handle;
#define NO_HANDLE ((Handle)-1)
typedef unsigned long long Integer_Pointer;
#define ROOT_KEY ((Handle) (Integer_Pointer)((int)0x80000001))
