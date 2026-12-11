typedef unsigned int tfxU32;
typedef unsigned int Plain_U32;
typedef unsigned int Other_U32;

struct Base {
    virtual int get() const;
    int value;
};
struct Derived : public Base {
    int extra;
};
struct Alone { int value; };

struct Holder {
    Plain_U32 plain;
    Other_U32 other;
    tfxU32 prefixed;
};
