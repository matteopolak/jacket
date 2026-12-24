struct Pair { int x; float y; };
struct Row { int values[4]; };
enum Hue { RED, BLUE };
struct Panel { _Bool lit[2]; enum Hue hue; int rows[2]; };

static const int LIST[3] = {1, 2, 3};
static const int PARTIAL[4] = {1, 2};
static const int PLACED[5] = {1, [3] = 7, 8};
static const unsigned WORDS[2] = {0xffffffffu, 3};
static const unsigned char BYTES[] = {0xff, 2};
static const float REALS[] = {1.5f, -2.0f};
static const char TEXT[] = "hi";
static const char *const NAMES[] = {"a", "b"};
static const int *const NONE[3] = {(void *)0, 0};
static const enum Hue HUES[2] = {BLUE, RED};
static const struct Pair PAIRS[2] = {{1, 2}, {3, 4}};
static const int GRID[2][2] = {{1, 2}, {3, 4}};
static const struct Row ROW = {.values = {[1] = 4}};

static const _Bool SWITCHES[3] = {1};
static const enum Hue SHADES[3] = {BLUE};
static const struct Panel PANEL = {{1}, 0, {1}};

static const int RANGE[4] = {[0 ... 2] = 5};
extern const int outside[2];
static int changing[2] = {1, 2};
