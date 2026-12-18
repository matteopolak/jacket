// Small vector and matrix helpers the simulation uses. Everything here is plain arithmetic and
// `sqrt`, so it gives the same bits on every target.
#scope_module

EPSILON :: 0.000001;
FLT_BIG :: 3.0e38;

// The length of `v`.
vlen :: inline (v: Vec3) -> float {
    return sqrt(v.x * v.x + v.y * v.y + v.z * v.z);
}

// The squared length of `v`.
vlen2 :: inline (v: Vec3) -> float {
    return v.x * v.x + v.y * v.y + v.z * v.z;
}

// `v` scaled to unit length, or zero if it has none.
vnorm :: inline (v: Vec3) -> Vec3 {
    l2 := v.x * v.x + v.y * v.y + v.z * v.z;
    if l2 < 0.000000000001 return .{};

    return v * (1 / sqrt(l2));
}

// Two unit vectors that, with unit `n`, form a right-handed frame.
tangents :: (n: Vec3) -> Vec3, Vec3 {
    t1: Vec3;

    if abs(n.x) >= 0.57735 t1 = vnorm(.{ n.y, -n.x, 0 });
    else t1 = vnorm(.{ 0, n.z, -n.y });

    return t1, cross(n, t1);
}

// The inverse of a matrix, or zero if it is singular. Built from cross products of the rows, so it
// stays the same bits on every target.
mat3_inverse :: (m: Mat3) -> Mat3 {
    r0, r1, r2 := row(m, 0), row(m, 1), row(m, 2);
    c0 := cross(r1, r2);
    c1 := cross(r2, r0);
    c2 := cross(r0, r1);
    det := dot(r0, c0);

    if abs(det) < 0.000000000001 return Mat3.ZERO;

    inv := 1 / det;

    return from_cols(c0 * inv, c1 * inv, c2 * inv);
}

// `R * m * R^T`: the matrix `m` expressed in the frame turned by `rot`.
mat3_rotated :: (rot: Mat3, m: Mat3) -> Mat3 {
    return rot * m * transpose(rot);
}

// The matrix `|v|^2 * I - v * v^T`, the parallel-axis term for a unit mass offset by `v`.
mat3_parallel :: (v: Vec3) -> Mat3 {
    d := dot(v, v);
    return from_rows(Vec3.{ d - v.x * v.x, -v.x * v.y, -v.x * v.z },
                     Vec3.{ -v.y * v.x, d - v.y * v.y, -v.y * v.z },
                     Vec3.{ -v.z * v.x, -v.z * v.y, d - v.z * v.z });
}

// The matrix `a * b^T`.
mat3_outer :: (a: Vec3, b: Vec3) -> Mat3 {
    return from_cols(a * b.x, a * b.y, a * b.z);
}

// The sum of the diagonal.
mat3_trace :: (m: Mat3) -> float {
    return m.cols[0].x + m.cols[1].y + m.cols[2].z;
}

// Advances rotation `q` by angular velocity `w` over `dt` (first order, renormalized).
quat_integrate :: (q: Quat, w: Vec3, dt: float) -> Quat {
    h := dt * 0.5;
    dq := Quat.{
        w.x * q.w + w.y * q.z - w.z * q.y,
        w.y * q.w + w.z * q.x - w.x * q.z,
        w.z * q.w + w.x * q.y - w.y * q.x,
        -w.x * q.x - w.y * q.y - w.z * q.z,
    };

    return normalize_or(Quat.{ q.x + dq.x * h, q.y + dq.y * h, q.z + dq.z * h, q.w + dq.w * h }, Quat.IDENTITY);
}

// `v` with the component along unit `n` removed.
reject :: inline (v: Vec3, n: Vec3) -> Vec3 {
    return v - n * dot(v, n);
}

// Pushes `value` onto `array` and counts a heap allocation in `counter` if the array had to grow.
push :: (array: *[..] $T, value: T, counter: *s32) {
    before := array.allocated;
    array_add(array, value);
    if array.allocated != before counter.* += 1;
}

// Makes room for `count` more items in `array`, counting an allocation if that grows it.
reserve_more :: (array: *[..] $T, count: int, counter: *s32) {
    before := array.allocated;
    array_reserve(array, array.count + count);
    if array.allocated != before counter.* += 1;
}

// Sorts `keys` ascending, in place (heap sort: no recursion and no scratch memory).
sort_u64 :: (keys: [] u64) {
    n := keys.count;

    i := n / 2 - 1;

    while i >= 0 {
        sift_down(keys, i, n);
        i -= 1;
    }

    end := n - 1;
    while end > 0 {
        t := keys[0];

        keys[0] = keys[end];
        keys[end] = t;
        sift_down(keys, 0, end);
        end -= 1;
    }
}

// Restores the heap property below `root` among the first `n` keys.
sift_down :: (keys: [] u64, root_index: int, n: int) {
    root := root_index;

    while true {
        child := root * 2 + 1;
        if child >= n break;
        if child + 1 < n && keys[child + 1] > keys[child] child += 1;
        if keys[root] >= keys[child] break;

        t := keys[root];

        keys[root] = keys[child];
        keys[child] = t;
        root = child;
    }
}

// Sorts `values` ascending by insertion; for the short lists of triangle ids a query returns.
sort_s32 :: (values: [] s32) {
    for i: 1..values.count - 1 {
        v := values[i];
        j := i - 1;

        while j >= 0 && values[j] > v {
            values[j + 1] = values[j];
            j -= 1;
        }

        values[j + 1] = v;
    }
}
