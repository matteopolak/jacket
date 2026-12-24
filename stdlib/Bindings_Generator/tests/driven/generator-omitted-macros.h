#define KEPT(x) (((unsigned int) (x)) + 1)
#define PRIVATE_TWICE(x) (((unsigned int) (x)) * 2)
#define USES_PRIVATE(x) (PRIVATE_TWICE(x) + 1)
#define PRIVATE_WORD unsigned int
#define WORD unsigned int
