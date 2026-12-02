// Translated from glam's tests (github.com/bitshifter/glam-rs, MIT OR Apache-2.0; license texts in
// ../LICENSE-glam-MIT and ../LICENSE-glam-APACHE), adapted to this API.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Math";

AFF_EPS :: 1.0e-6;

three_dimensional_affines :: ($A: Type) {
    T :: A.T;
    V3 :: Vec(3, T);
    Q :: Quat_Of(T);

    deg :: (d: T) -> T {
        return radians(d);
    }

    m := from_axis_angle(A, V3.Z, deg(90));

    expect(approx_equal(transform_vector(m, V3.Y), V3.{ -1, 0, 0 }, AFF_EPS), "axis angle");

    srt := from_scale_rotation_translation(A, V3.{ 0.5, 1.5, 2 }, rotation_x(Q, deg(90)), V3.{ 1, 2, 3 });

    expect(approx_equal(transform_vector(srt, V3.Y), V3.{ 0, 0, 1.5 }, AFF_EPS), "srt vector");
    expect(approx_equal(transform_point(srt, V3.Y), V3.{ 1, 2, 4.5 }, AFF_EPS), "srt point");
    expect(transform_point(scale(A, V3.{ 2, 4, 8 }), V3.ONE) == V3.{ 2, 4, 8 }, "scale");
    expect(transform_point(translation(A, V3.{ 1, 2, 3 }), V3.ZERO) == V3.{ 1, 2, 3 }, "translation");

    inv, ok := inverse(A.IDENTITY);

    expect(ok && approx_equal(inv, A.IDENTITY, AFF_EPS), "identity inverse");

    rotz := rotation_z(A, deg(90));
    rotz_inv := inverse(rotz);

    expect(approx_equal(A.IDENTITY, rotz * rotz_inv, AFF_EPS) && approx_equal(A.IDENTITY, rotz_inv * rotz, AFF_EPS), "rotation inverse");

    trans := translation(A, V3.{ 1, 2, 3 });
    trans_inv := inverse(trans);

    expect(approx_equal(A.IDENTITY, trans * trans_inv, AFF_EPS) && approx_equal(A.IDENTITY, trans_inv * trans, AFF_EPS), "translation inverse");

    sc := scale(A, V3.{ 4, 5, 6 });
    sc_inv := inverse(sc);

    expect(approx_equal(A.IDENTITY, sc * sc_inv, AFF_EPS) && approx_equal(A.IDENTITY, sc_inv * sc, AFF_EPS), "scale inverse");

    all3 := sc * rotz * trans;
    all3_inv := inverse(all3);

    expect(approx_equal(A.IDENTITY, all3 * all3_inv, 1.0e-5) && approx_equal(A.IDENTITY, all3_inv * all3, 1.0e-5), "combined inverse");
    expect(approx_equal(all3_inv, trans_inv * rotz_inv * sc_inv, AFF_EPS), "inverse of a product");

    // A shear.
    shear := from_axis_angle(A, V3.X, 0.5) * scale(A, V3.{ 1, 0.5, 2 }) * from_axis_angle(A, V3.X, -0.5);
    shear_inv := inverse(shear);

    expect(approx_equal(A.IDENTITY, shear * shear_inv, 1.0e-5) && approx_equal(A.IDENTITY, shear_inv * shear, 1.0e-5), "shear inverse");

    zero: A;
    zero.basis = Mat(3, T).ZERO;
    _, ok = inverse(zero);
    expect(!ok, "a zero basis has no inverse");

    // The same transform as a matrix.
    expect(approx_equal(convert(Mat(4, T), srt), from_scale_rotation_translation(Mat(4, T), V3.{ 0.5, 1.5, 2 }, rotation_x(Q, deg(90)), V3.{ 1, 2, 3 }), AFF_EPS), "as a matrix");
    expect(convert(A, convert(Mat(4, T), srt)) == srt, "round trip through a matrix");

    s, r, t := to_scale_rotation_translation(srt);

    expect(approx_equal(s, V3.{ 0.5, 1.5, 2 }, 1.0e-5) && approx_equal(t, V3.{ 1, 2, 3 }, AFF_EPS), tprint("decompose: % %", s, t));
    expect(approx_equal(from_scale_rotation_translation(A, s, r, t), srt, 1.0e-5), "decompose rebuilds");
}

three_dimensional_affines :: () {
    three_dimensional_affines(Affine3);
    three_dimensional_affines(DAffine3);
} @test

two_dimensional_affines :: () {
    a := translation(Affine2, Vec2.{ 1, 2 }) * rotation(Affine2, PI / 2) * scale(Affine2, Vec2.{ 2, 3 });

    expect(approx_equal(transform_point(a, Vec2.{ 1, 1 }), Vec2.{ -2, 4 }, 1.0e-5), tprint("placement: %", transform_point(a, Vec2.{ 1, 1 })));
    expect(approx_equal(transform_vector(a, Vec2.{ 1, 0 }), Vec2.{ 0, 2 }, 1.0e-5), "vector");

    inv, ok := inverse(a);

    expect(ok && approx_equal(inv * a, Affine2.IDENTITY, 1.0e-5), "inverse");
    expect(approx_equal(convert(Mat3, a), translation(Mat3, Vec2.{ 1, 2 }) * rotation(Mat3, PI / 2) * scale(Mat3, Vec2.{ 2, 3 }), 1.0e-5), "as a Mat3");
    expect(Affine2.{} == Affine2.IDENTITY && is_finite(a), "identity and finite");
} @test
