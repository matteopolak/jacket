/* A handle whose struct is named by joining tokens, as Vulkan's are. */
#define DEFINE_HANDLE(object) typedef struct object##_T *object;

DEFINE_HANDLE(Device)
int device_count(Device device);
