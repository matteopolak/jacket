// Compares against values computed in Python by tools/stdlib_conformance/linear.py (exact fractions
// for integer matrices, float64 elsewhere), which `jacket test` runs into the output directory.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Math";
Env_Output :: #import "Extensions/Environment";
Env_Output_File :: #import "File";

#insert #run Env_Output_File.read_entire_file(Env_Output.output_path("linear-conformance/expected.jai"));

// float64 results agree with the exact values to about 1e-12 relative; float32 to about 1e-5.
F64 :: 1.0e-12;

mat_from :: ($M: Type, elements: [$K] float64) -> M {
    m: M = ---;
    for elements m.e[it_index] = cast(M.T) it;
    return m;
}

quat_from :: ($Q: Type, elements: [4] float64) -> Q {
    return .{ cast(Q.T) elements[0], cast(Q.T) elements[1], cast(Q.T) elements[2], cast(Q.T) elements[3] };
}

// The largest elementwise difference, scaled by the largest element of `b` (at least 1).
relative_error :: (a: $M/Mat, b: M) -> M.T {
    worst: M.T = 0;
    largest: M.T = 1;

    for 0..M.N * M.N - 1 {
        worst = max(worst, abs(a.e[it] - b.e[it]));
        largest = max(largest, abs(b.e[it]));
    }

    return worst / largest;
}

same_rotation :: (a: $Q/Quat_Of, b: Q, epsilon: Q.T) -> bool {
    return approx_equal(a, b, epsilon) || approx_equal(a, -b, epsilon);
}

check_matrix_cases :: ($N: int, cases: [] $C) {
    for cases {
        a := mat_from(Mat(N, float64), it.a);
        b := mat_from(Mat(N, float64), it.b);
        inv, ok := inverse(a);

        expect(a * b == mat_from(Mat(N, float64), it.product), tprint("product %: %", it_index, a * b));
        expect(abs(determinant(a) - it.determinant) <= F64 * max(cast(float64) 1, abs(it.determinant)), tprint("determinant %: % vs %", it_index, determinant(a), it.determinant));
        expect(ok && relative_error(inv, mat_from(Mat(N, float64), it.inverse)) <= 1.0e-10, tprint("inverse %: %", it_index, inv));

        // float32 gets the same answers within its precision.
        a32 := mat_from(Mat(N, float32), it.a);
        inv32, ok32 := inverse(a32);

        expect(ok32 && relative_error(inv32, mat_from(Mat(N, float32), it.inverse)) <= 2.0e-4, tprint("float32 inverse %: %", it_index, inv32));
        expect(a32 * mat_from(Mat(N, float32), it.b) == mat_from(Mat(N, float32), it.product), tprint("float32 product %", it_index));
    }
}

products_determinants_and_inverses_match_exact_fractions :: () {
    check_matrix_cases(2, MATRIX_CASES2);
    check_matrix_cases(3, MATRIX_CASES3);
    check_matrix_cases(4, MATRIX_CASES4);
} @test

euler_angles_match_axis_by_axis_products :: () {
    for EULER_CASES {
        order := cast(Euler_Order) it.order;
        a, b, c := it.angles[0], it.angles[1], it.angles[2];
        expected := mat_from(DMat3, it.matrix);
        expected_q := quat_from(DQuat, it.quaternion);

        m := from_euler(DMat3, order, a, b, c);
        q := from_euler(DQuat, order, a, b, c);

        expect(approx_equal(m, expected, F64), tprint("from_euler(DMat3, %) case %: %", order, it_index, m));
        expect(same_rotation(q, expected_q, F64), tprint("from_euler(DQuat, %) case %: %", order, it_index, q));
        expect(approx_equal(convert(Mat3, from_euler(DMat4, order, a, b, c)), from_euler(Mat3, order, cast(float32) a, cast(float32) b, cast(float32) c), 1.0e-5), tprint("float32 % case %", order, it_index));

        // Conversions between the forms, and back to the angles.
        expect(same_rotation(from_mat(DQuat, expected), expected_q, F64), tprint("from_mat % case %", order, it_index));
        expect(approx_equal(from_quat(DMat3, expected_q), expected, F64), tprint("from_quat % case %", order, it_index));

        ra, rb, rc := to_euler(expected, order);

        expect(abs(ra - a) <= 1.0e-9 && abs(rb - b) <= 1.0e-9 && abs(rc - c) <= 1.0e-9, tprint("to_euler(DMat3, %) case %: % % % vs % % %", order, it_index, ra, rb, rc, a, b, c));
        qa, qb, qc := to_euler(expected_q, order);

        expect(abs(qa - a) <= 1.0e-9 && abs(qb - b) <= 1.0e-9 && abs(qc - c) <= 1.0e-9, tprint("to_euler(DQuat, %) case %", order, it_index));
    }
} @test

slerp_matches_powers_of_the_relative_rotation :: () {
    for SLERP_CASES {
        a := quat_from(DQuat, it.a);
        b := quat_from(DQuat, it.b);
        q := slerp(a, b, it.t);

        expect(same_rotation(q, quat_from(DQuat, it.expected), 1.0e-9), tprint("slerp case %: % vs %", it_index, q, it.expected));

        q32 := slerp(quat_from(Quat, it.a), quat_from(Quat, it.b), cast(float32) it.t);

        expect(same_rotation(q32, quat_from(Quat, it.expected), 1.0e-4), tprint("float32 slerp case %", it_index));
    }
} @test

placements_match_translation_rotation_scale_products :: () {
    for PLACEMENT_CASES {
        s := DVec3.{ it.scale[0], it.scale[1], it.scale[2] };
        r := quat_from(DQuat, it.rotation);
        tr := DVec3.{ it.translation[0], it.translation[1], it.translation[2] };
        expected := mat_from(DMat4, it.matrix);

        m := from_scale_rotation_translation(DMat4, s, r, tr);

        expect(relative_error(m, expected) <= F64, tprint("from_scale_rotation_translation case %: %", it_index, m));

        s2, r2, t2 := to_scale_rotation_translation(expected);

        expect(approx_equal(s2, s, 1.0e-9) && same_rotation(r2, r, 1.0e-9) && approx_equal(t2, tr, 1.0e-9), tprint("to_scale_rotation_translation case %", it_index));

        a := from_scale_rotation_translation(DAffine3, s, r, tr);

        expect(relative_error(convert(DMat4, a), expected) <= F64, tprint("affine placement case %", it_index));
    }
} @test

perspectives_match_the_depths_they_must_give :: () {
    for PROJECTION_CASES {
        fov, aspect, near, far := it.fov, it.aspect, it.near, it.far;

        expect(relative_error(perspective_rh_zo(DMat4, fov, aspect, near, far), mat_from(DMat4, it.rh_zo)) <= F64, tprint("rh_zo case %", it_index));
        expect(relative_error(perspective_lh_zo(DMat4, fov, aspect, near, far), mat_from(DMat4, it.lh_zo)) <= F64, tprint("lh_zo case %", it_index));
        expect(relative_error(perspective_rh_no(DMat4, fov, aspect, near, far), mat_from(DMat4, it.rh_no)) <= F64, tprint("rh_no case %", it_index));
        expect(relative_error(perspective_lh_no(DMat4, fov, aspect, near, far), mat_from(DMat4, it.lh_no)) <= F64, tprint("lh_no case %", it_index));
        expect(relative_error(perspective_infinite_reverse_rh_zo(DMat4, fov, aspect, near), mat_from(DMat4, it.infinite_reverse_rh_zo)) <= F64, tprint("infinite_reverse_rh_zo case %", it_index));
        expect(relative_error(perspective_infinite_reverse_lh_zo(DMat4, fov, aspect, near), mat_from(DMat4, it.infinite_reverse_lh_zo)) <= F64, tprint("infinite_reverse_lh_zo case %", it_index));

        f32 := perspective_rh_zo(Mat4, cast(float32) fov, cast(float32) aspect, cast(float32) near, cast(float32) far);

        expect(relative_error(f32, mat_from(Mat4, it.rh_zo)) <= 1.0e-5, tprint("float32 rh_zo case %", it_index));
    }

    for ORTHOGRAPHIC_CASES {
        l, r, b, top, n, f := it.left, it.right, it.bottom, it.top, it.near, it.far;

        expect(relative_error(orthographic_rh_zo(DMat4, l, r, b, top, n, f), mat_from(DMat4, it.rh_zo)) <= F64, tprint("ortho rh_zo case %", it_index));
        expect(relative_error(orthographic_lh_zo(DMat4, l, r, b, top, n, f), mat_from(DMat4, it.lh_zo)) <= F64, tprint("ortho lh_zo case %", it_index));
        expect(relative_error(orthographic_rh_no(DMat4, l, r, b, top, n, f), mat_from(DMat4, it.rh_no)) <= F64, tprint("ortho rh_no case %", it_index));
        expect(relative_error(orthographic_lh_no(DMat4, l, r, b, top, n, f), mat_from(DMat4, it.lh_no)) <= F64, tprint("ortho lh_no case %", it_index));
    }
} @test
