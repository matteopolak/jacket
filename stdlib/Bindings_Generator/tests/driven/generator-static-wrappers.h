/* Helpers a header defines `static inline`, which the library has no symbol for. */
typedef struct Point { int x, y; } Point;
typedef unsigned int Flags32;

static inline int point_sum(const Point *a, Flags32 scale) { return (a->x + a->y) * (int) scale; }
static inline void point_clear(Point *p) { p->x = 0; p->y = 0; }
static inline Point point_origin(void) { Point p = { 0, 0 }; return p; }

int point_count(void);
/* Types whose name goes inside them. */
typedef int (*Callback)(int);
static inline int first_of(const int v[3]) { return v[0]; }
static inline float trace(float m[2][2]) { return m[0][0] + m[1][1]; }
static inline int row_sum(int (*rows)[3], int (**more)[3]) { return (*rows)[0] + (**more)[0]; }
static inline int apply(int (*callback)(int value, int (*next)(int)), Callback last) { return callback(1, last); }
static inline int apply_all(int (*const callbacks[2])(int), int value) { return callbacks[0](value); }
static inline int (*chosen(int which))(int) { (void) which; return 0; }
