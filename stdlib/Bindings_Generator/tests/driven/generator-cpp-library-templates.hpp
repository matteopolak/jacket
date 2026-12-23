#include <cstdint>
#include <functional>
#include <memory>
#include <type_traits>

template <class T> struct Handle {
    Handle(std::nullptr_t) noexcept;
    template <class Other>
    Handle(const Handle<Other> &other, typename std::enable_if_t<std::is_convertible_v<Other *, T *>> * = nullptr) noexcept;
    T *object;
};

struct Button {
    std::int32_t width;
    std::uint64_t id;
    int area(int height) const;
    void on_press(const std::function<void(Button *)> &pressed) const;
    void keep(const std::unique_ptr<int> &owner) const;
};
