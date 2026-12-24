typedef struct Thing Thing;
Thing *open_thing(const char *path, int mode);

typedef struct Screen_Info { int width; } Screen_Info;
typedef struct Display Display;
typedef struct Private_Display_Record { int fd; Screen_Info *screens; int default_screen; } *Private_Display;

typedef unsigned int Flags;
#define FLAG_VISIBLE ((Flags) 0x10)

// Packs a version: the casts give both parameters their type.
#define MAKE_VERSION(major, minor) ((((unsigned int)(major)) << 22U) | ((unsigned int)(minor)))
#define VERSION_MAJOR(version) (((unsigned int)(version) >> 22U) & 0x7FU)
#define NEXT_MAJOR(version, step) (VERSION_MAJOR(version) + (step))
#define IS_VISIBLE(flags) (((flags) & FLAG_VISIBLE) != 0)
#define OPEN_FOR_READING(path) open_thing(path, 1)
#define DISPLAY_FD(display) (((Private_Display)(display))->fd)
#define SCREEN_OF(display, index) (&((Private_Display)(display))->screens[index])
#define DEFAULT_SCREEN_OF(display) SCREEN_OF(display, ((Private_Display)(display))->default_screen)
#define TWICE(x) ((x) * 2)
// A body continued over lines.
#define CLEAR_SCREEN(screen) \
{                          \
    (screen)->width = 0;   \
}
// Enumerators in a body are integers, as in C: they are passed to integer parameters and compared with the enum.
typedef enum Filter_Kind { FILTER_KIND_POINT = 0, FILTER_KIND_LINEAR = 1 } Filter_Kind;
#define KIND_AT(bits, shift) ((Filter_Kind)(((bits) >> (shift)) & 3))
#define PACK_LINEAR(shift) (FILTER_KIND_LINEAR << (shift))
#define IS_LINEAR_AT(bits, shift) (KIND_AT(bits, shift) == FILTER_KIND_LINEAR)
