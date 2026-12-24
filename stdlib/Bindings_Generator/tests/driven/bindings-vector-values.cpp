#include "bindings-vector-values.hpp"

Vec add(Vec a, Vec b) { return a.plus(b); }
Vec scale(const Vec &a, float by) { return Vec(a.f[0] * by, a.f[1] * by, a.f[2] * by); }
Lanes twice(Lanes a) {
    Vec value;
    value.lanes = a;
    return value.plus(value).lanes;
}
Box box_around(Vec center, float half) {
    return Box{center.plus(Vec::splat(-half)), center.plus(Vec::splat(half)), 7};
}
float volume(Box box) {
    return (box.high.f[0] - box.low.f[0]) * (box.high.f[1] - box.low.f[1]) * (box.high.f[2] - box.low.f[2]);
}
void offset(Vec &value, Vec by) { value = value.plus(by); }

struct Unseen {};
Reader::~Reader() {}
void Reader::take(Unseen) const {}

int seq::total(Span<const int> values) {
    int sum = 0;
    for (unsigned long long i = 0; i < values.size; i++) sum += values.data[i];
    return sum;
}
seq::Span<int> seq::head(Span<int> all, int count) { return Span<int>{all.data, (unsigned long long) count}; }
int seq::longest(const Span<const char *const> &names) { return (int) names.size; }
