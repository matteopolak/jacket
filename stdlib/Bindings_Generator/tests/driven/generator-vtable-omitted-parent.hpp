#include <vtable_root.hpp>

struct Device : Root {
    virtual int Create(int kind) = 0;
};

struct Device1 : Device {
    virtual int Create1(int kind) = 0;
};
