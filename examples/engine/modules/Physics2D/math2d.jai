// 2D math the physics engine uses: a rotation kept as a cosine and sine pair (so the hot loops
// never call trigonometry), rigid transforms, small vector helpers and axis-aligned boxes. Only
// `+ - * /` and `sqrt` appear here, so results are the same on every target.

#scope_export

// A rotation stored as its cosine and sine. Built from an angle with [rot2] (which uses the
// engine's deterministic `dsincos`); composing and applying rotations is plain multiplication.
//
// ```jai
// q := rot2(PI / 2);
// v := rot_apply(q, Vec2.{ 1, 0 });
// assert(abs(v.x) < 0.0001 && abs(v.y - 1) < 0.0001);
// ```
Rot2 :: struct {
    c: float = 1;
    s: float;
}

// A rigid transform: rotate by `q`, then translate by `p`.
Xf2D :: struct {
    p: Vec2;
    q: Rot2;
}

// The rotation by `angle` radians.
rot2 :: (angle: float) -> Rot2 {
    s, c := dsincos(angle);
    return .{ c, s };
}

// The angle of `q` in (-PI, PI].
rot_angle :: (q: Rot2) -> float {
    return datan2(q.s, q.c);
}

// The rotation that applies `b` first and then `a`: `rot_apply(rot_mul(a, b), v)` equals
// `rot_apply(a, rot_apply(b, v))`.
rot_mul :: (a: Rot2, b: Rot2) -> Rot2 {
    return .{ a.c * b.c - a.s * b.s, a.s * b.c + a.c * b.s };
}

// The rotation that takes `a` to `b`: `rot_mul(inverse(a), b)`.
rot_mul_inv :: (a: Rot2, b: Rot2) -> Rot2 {
    return .{ a.c * b.c + a.s * b.s, a.c * b.s - a.s * b.c };
}

// `v` rotated by `q`.
rot_apply :: (q: Rot2, v: Vec2) -> Vec2 {
    return .{ q.c * v.x - q.s * v.y, q.s * v.x + q.c * v.y };
}

// `v` rotated by the inverse of `q`.
rot_apply_inv :: (q: Rot2, v: Vec2) -> Vec2 {
    return .{ q.c * v.x + q.s * v.y, -q.s * v.x + q.c * v.y };
}

// `q` scaled to length one.
rot_normalize :: (q: Rot2) -> Rot2 {
    mag := sqrt(q.s * q.s + q.c * q.c);
    if mag <= 0 return .{};
    inv := 1 / mag;

    return .{ q.c * inv, q.s * inv };
}

// `q` turned by a small angle `delta`, renormalized. This is how the solver advances rotation.
rot_integrate :: (q: Rot2, delta: float) -> Rot2 {
    c := q.c - delta * q.s;
    s := q.s + delta * q.c;
    mag := sqrt(s * s + c * c);

    if mag <= 0 return .{};

    inv := 1 / mag;

    return .{ c * inv, s * inv };
}

// `a` turned towards `b` by the fraction `t` of the straight-line path, renormalized.
rot_nlerp :: (a: Rot2, b: Rot2, t: float) -> Rot2 {
    c := (1 - t) * a.c + t * b.c;
    s := (1 - t) * a.s + t * b.s;
    mag := sqrt(s * s + c * c);

    if mag <= 0 return a;

    inv := 1 / mag;

    return .{ c * inv, s * inv };
}

// `v` moved by the transform.
xf_apply :: (xf: Xf2D, v: Vec2) -> Vec2 {
    return rot_apply(xf.q, v) + xf.p;
}

// `v` taken into the local frame of the transform.
xf_apply_inv :: (xf: Xf2D, v: Vec2) -> Vec2 {
    return rot_apply_inv(xf.q, v - xf.p);
}

// The transform that maps coordinates local to `b` into coordinates local to `a`.
xf_relative :: (a: Xf2D, b: Xf2D) -> Xf2D {
    return .{ rot_apply_inv(a.q, b.p - a.p), rot_mul_inv(a.q, b.q) };
}

// The z component of the 3D cross product of two 2D vectors.
det2 :: inline (a: Vec2, b: Vec2) -> float {
    return a.x * b.y - a.y * b.x;
}

// The cross product of the z axis scaled by `s` with `v`: `v` turned a quarter turn left, times `s`.
cross_sv :: inline (s: float, v: Vec2) -> Vec2 {
    return .{ -s * v.y, s * v.x };
}

// The cross product of `v` with the z axis scaled by `s`: `v` turned a quarter turn right, times `s`.
cross_vs :: inline (v: Vec2, s: float) -> Vec2 {
    return .{ s * v.y, -s * v.x };
}

// `v` turned a quarter turn counter-clockwise.
perp_left :: inline (v: Vec2) -> Vec2 {
    return .{ -v.y, v.x };
}

// `v` turned a quarter turn clockwise.
perp_right :: inline (v: Vec2) -> Vec2 {
    return .{ v.y, -v.x };
}

// `v` scaled to length one, and its original length. A vector shorter than `1e-12` gives zero.
split_length :: (v: Vec2) -> unit: Vec2, length: float {
    len := sqrt(v.x * v.x + v.y * v.y);
    if len < 0.000000000001 return .{}, 0;
    inv := 1 / len;

    return .{ v.x * inv, v.y * inv }, len;
}

// `v` scaled to length one (zero for a vector shorter than `1e-12`).
unit2 :: (v: Vec2) -> Vec2 {
    u := split_length(v);
    return u;
}
