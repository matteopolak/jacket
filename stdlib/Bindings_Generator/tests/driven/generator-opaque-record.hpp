// Ours: records whose C++ layout has no Jai form
//= exit 0
template <typename T> struct Track {
    T *values;
    int count;
};

struct Float_Track : Track<float> {};

struct Named {
    const char *label;
};
struct Counted {
    int count;
};
struct Both : Named, Counted {
    int own;
};

struct Holder {
    Both both;
    Float_Track track;
    Both *next;
};
