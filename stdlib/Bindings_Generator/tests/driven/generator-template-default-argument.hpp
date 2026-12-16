typedef unsigned short Count16;
typedef int Flags;

template<typename T, int Capacity, typename Size = Count16>
struct SmallStack {
    T items[Capacity];
    Size size = 0;
};

struct Owner {
    SmallStack<Flags, 3> flags;
    float scale;
};
