// Ours: a member whose C++ type has no Jai form
//= exit 0
template <bool Const> struct Control {
    template <typename T, bool> struct Qualified {
        typedef const T type;
    };
    template <typename T> struct Qualified<T, false> {
        typedef T type;
    };

    typename Qualified<int, Const>::type *values;
    float interval;
};

struct Animation {
    int before;
    Control<false> control;
    int after;
};

struct Clip {
    Animation animation;
};

// A reference takes a pointer's room, whatever it refers to.
struct Player {
    Control<false> &control;
    int frame;
};
