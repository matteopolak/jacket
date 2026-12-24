#include <hash.hpp>

struct Handle {
    int id;
};

template <class T>
struct Shared {
    T *object;
};

namespace base {
template <class T>
struct hash<Shared<T>> {
    int salt;
};
}
