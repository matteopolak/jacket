class Gate {
public:
    Gate();
    ~Gate();
};

class Wing : public virtual Gate {
public:
    ~Wing();
};

template <typename T> class Box {
public:
    ~Box() {}
    T value;
};
