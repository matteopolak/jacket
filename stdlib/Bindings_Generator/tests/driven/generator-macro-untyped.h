#define CENTER_MASK 0x2FFF0000u
#define CENTER_DISPLAY(n) (CENTER_MASK | (n))
#define CENTER CENTER_DISPLAY(0)
#define PAIR_SIZE (sizeof(int) * 2)
