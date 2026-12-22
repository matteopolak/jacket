// The system header the namespace comes from.
namespace base {
template <bool Value>
struct constant {
    static constexpr bool value = Value;
};
template <class T>
struct is_plain : constant<__is_pod(T)> {};
template <class T>
struct hash;
}
