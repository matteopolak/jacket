#include <stddef.h>

typedef enum Mode { Mode_Undefined = 0, Mode_Fast = 1, Mode_Slow = 2 } Mode;

typedef struct Inner { void *data; size_t length; } Inner;
#define INNER_INIT ((Inner) { NULL, 99 })

typedef struct Config {
    Inner name;
    Mode mode;
    int count;
    double scale;
    void *user;
} Config;
#define CONFIG_INIT ((Config) { INNER_INIT, Mode_Fast, 7, 0., NULL })

typedef struct Plain { int a; } Plain;

typedef struct Tiny { void *data; unsigned char width; } Tiny;
#define TINY_INIT ((Tiny) { NULL, 5u })

typedef struct Holder { Tiny tiny; } Holder;
#define HOLDER_INIT ((Holder) { TINY_INIT })

typedef struct Outer { Holder holder; } Outer;
#define OUTER_INIT ((Outer) { HOLDER_INIT })
