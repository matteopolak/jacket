// Translated from glam's tests (github.com/bitshifter/glam-rs, MIT OR Apache-2.0; license texts in
// ../LICENSE-glam-MIT and ../LICENSE-glam-APACHE), adapted to this API.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Math";

ORDERS :: Euler_Order.[.XYZ, .XZY, .YXZ, .YZX, .ZXY, .ZYX];

// The rotation about axis 0, 1 or 2.
about :: ($Q: Type, axis: int, angle: Q.T) -> Q {
    if axis == 0 return rotation_x(Q, angle);
    if axis == 1 return rotation_y(Q, angle);
    return rotation_z(Q, angle);
}

// Each order applied to every angle from -180 to 180 degrees in 30-degree steps, gimbal lock
// included: the angles read back build the same rotation, and the rotation is the product of the
// three axis rotations.
euler_round_trips :: ($Q: Type, epsilon: Q.T) {
    T :: Q.T;

    for order: ORDERS {
        first, second, third := axes_of(order);

        for i: -6..6 for j : -6..6 for k : -6..6 {
            a := radians(cast(T) (i * 30));
            b := radians(cast(T) (j * 30));
            c := radians(cast(T) (k * 30));
            q := from_euler(Q, order, a, b, c);

            ra, rb, rc := to_euler(q, order);
            back := from_euler(Q, order, ra, rb, rc);

            expect(approx_equal(q, back, epsilon) || approx_equal(q, -back, epsilon), tprint("% (%, %, %) read back as (%, %, %)", order, i * 30, j * 30, k * 30, degrees(ra), degrees(rb), degrees(rc)));

            product := about(Q, first, a) * about(Q, second, b) * about(Q, third, c);

            expect(approx_equal(q, product, epsilon) || approx_equal(q, -product, epsilon), tprint("% (%, %, %) is not the axis product", order, i * 30, j * 30, k * 30));

            m := from_euler(Mat(3, T), order, a, b, c);
            ma, mb, mc := to_euler(m, order);

            expect(approx_equal(m, from_euler(Mat(3, T), order, ma, mb, mc), epsilon * 4), tprint("Mat3 % (%, %, %)", order, i * 30, j * 30, k * 30));
        }
    }
}

axes_of :: (order: Euler_Order) -> int, int, int {
    if order == {
        case .XYZ; return 0, 1, 2;
        case .XZY; return 0, 2, 1;
        case .YXZ; return 1, 0, 2;
        case .YZX; return 1, 2, 0;
        case .ZXY; return 2, 0, 1;
        case; return 2, 1, 0;
    }
}

euler_round_trips :: () {
    // glam allows 1e-3 for float32, which loses precision near gimbal lock, and 1e-8 for float64.
    euler_round_trips(Quat, 1.0e-3);
    euler_round_trips(DQuat, 1.0e-8);
} @test

a_new_euler_is_the_identity :: () {
    expect(from_euler(Quat, .YXZ, 0, 0, 0) == Quat.IDENTITY, "zero angles");
    expect(from_euler(Mat4, .ZYX, 0, 0, 0) == Mat4.IDENTITY, "zero angles matrix");
} @test

// Close to gimbal lock the three angles still build the rotation they were read from, to the
// accuracy of the element type, and within rounding of it the third angle is zero.
euler_angles_near_gimbal_lock :: ($T: Type, epsilon: T) {
    M :: Mat(3, T);

    for order: ORDERS {
        for offset: float64.[0.1, 0.003, 0.0014, 0.001, 0.0001, 0.000001, 0] {
            for side: float64.[1, -1] {
                middle := cast(T) (side * (DHALF_PI - offset));
                m := from_euler(M, order, cast(T) 0.5, middle, cast(T) 0.7);
                a, b, c := to_euler(m, order);

                expect(approx_equal(m, from_euler(M, order, a, b, c), epsilon), tprint("% at % from the pole: (%, %, %)", order, offset, a, b, c));
                if offset == 0 expect(c == 0, tprint("% at the pole has third angle %", order, c));
            }
        }
    }
}

angles_near_gimbal_lock :: () {
    euler_angles_near_gimbal_lock(float32, 2.0e-6);
    euler_angles_near_gimbal_lock(float64, 1.0e-14);
} @test
