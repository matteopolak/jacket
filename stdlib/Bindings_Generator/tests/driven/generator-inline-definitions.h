// A C++ header with functions that its library has no symbol for.
#pragma once

typedef unsigned int Shape_Status;

inline bool shape_ok(Shape_Status status) { return status == 0; }
inline int shape_twice(int value) { return value * 2; }
inline float shape_twice(float value) { return value * 2; }
static inline int shape_own(void) { return 1; }
int shape_count(void);
void shape_removed(int) = delete;

namespace geometry {
struct Point {
    int x, y;
    Point() : x(1), y(2) {}
    Point(int both) : x(both), y(both) {}
    Point(const int sides[2], int rows[][2], int (&whole)[3], int measure(int)) : x(sides[0] + rows[0][1]), y(measure(whole[2])) {}
    Point(const Point &) = delete;
    ~Point() { x = 0; }
    int sum() const { return x + y; }
    int (*callback())(int) { return nullptr; }
    static int dimensions() { return 2; }
    int sides();
    int area();
    virtual int faces() { return 0; }

protected:
    int guarded() { return x; }
};

inline int Point::sides() { return 0; }
}
