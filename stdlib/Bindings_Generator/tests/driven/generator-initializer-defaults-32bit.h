#include <stddef.h>
#include <stdint.h>

typedef struct View { const char *data; size_t length; } View;
#define VIEW_INIT ((View) { NULL, SIZE_MAX })

typedef struct Queue { void *next; View label; } Queue;
#define QUEUE_INIT ((Queue) { NULL, VIEW_INIT })

typedef struct Device { View label; Queue queue; } Device;
#define DEVICE_INIT ((Device) { VIEW_INIT, QUEUE_INIT })
