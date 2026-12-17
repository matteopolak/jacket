#import "Basic";
#import "Sort";

by_axis :: (a: *s64, b: *s64, axis: s64) -> s64 {
    return ifx a.* * axis < b.* * axis then -1 else 1;
}

by_distance :: (a: s64, b: s64, origin: s64) -> s64 {
    return (a - origin) * (a - origin) - (b - origin) * (b - origin);
}

main :: () {
    values := s64.[3, 1, 2];
    pointers: [3] *s64;

    for 0..2 pointers[it] = *values[it];

    quick_sort(pointers, -1, by_axis);
    assert(pointers[0].* == 3 && pointers[2].* == 1);

    many: [100] s64;
    for 0..99 many[it] = (it * 37) % 100;

    quick_sort(many, 50, by_distance);
    for 1..99 assert((many[it - 1] - 50) * (many[it - 1] - 50) <= (many[it] - 50) * (many[it] - 50));

    small := s64.[8, 1, 5, 4];

    intro_sort(small, 5, by_distance);
    insertion_sort(small, 5, by_distance);
    assert(small[0] == 5 && small[3] == 1);

    plain := s64.[3, 1, 2];

    quick_sort(plain, (a: s64, b: s64) -> s64 {
        return a - b;
    });
    assert(plain[0] == 1 && plain[2] == 3);
    print("ok\n");
}

// Cites: [@jai-toolbox/math, triangle_bounding_volume_hierarchy.jai:81], [@jblow-stream-delivering-value-people, 1:19:22]
//= stdout
//| ok
