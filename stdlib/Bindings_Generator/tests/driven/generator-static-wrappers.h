/* Helpers a header defines `static inline`, which the library has no symbol for. */
typedef struct Point { int x, y; } Point;
typedef unsigned int Flags32;

static inline int point_sum(const Point *a, Flags32 scale) { return (a->x + a->y) * (int) scale; }
static inline void point_clear(Point *p) { p->x = 0; p->y = 0; }
static inline Point point_origin(void) { Point p = { 0, 0 }; return p; }

int point_count(void);
