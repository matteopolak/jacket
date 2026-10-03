typedef void (*handler_t)(int);

#define HANDLER_DEFAULT ((handler_t) 0)
#define HANDLER_IGNORE ((handler_t) 1)
#define HANDLER_ERROR ((handler_t) -1)
