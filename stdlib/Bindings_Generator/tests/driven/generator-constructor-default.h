struct Vec2 {
    float x, y;
    Vec2(float a, float b) { x = a; y = b; }
};

namespace Lib {
void Place(Vec2 size = Vec2(0.0f, 1.0f));
}
