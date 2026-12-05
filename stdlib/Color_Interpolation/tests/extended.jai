// test: skip_on(.WASM, reason = "needs a native window, and Window_Type has no wasm target")
#import "Basic";
#import "Math";
S :: #import "Sloppy_Math";
G :: #import "GetRect";

main :: () {
    assert(S.min_of_type(float32) == FLOAT32_MIN);
    assert(S.min_of_type(s16) == -32768 && S.max_of_type(u64) == 0xffff_ffff_ffff_ffff);
    q: Quaternion;

    set_from_axis_and_angle(*q, xyz(0, 0, 1), PI / 2);
    v := rotate(xyz(1, 0, 0), q);

    assert(abs(v.x) < 0.000001 && abs(v.y - 1) < 0.000001);
    r := rotation_matrix(Matrix4, q);
    recovered := get_rotation(r);

    assert(abs(abs(dot(q, recovered)) - 1) < 0.000001);
    m := multiply(make_translation_matrix4(xyz(3, 4, 5)), make_scale_matrix4(xyz(2, 3, 4)));
    ok, inv := inverse(m);

    assert(ok);
    product := multiply(m, inv);
    for i: 0..15 assert(abs(product.floats[i] - Matrix4_Identity.floats[i]) < 0.000001);

    assert(abs(determinant(m) - 24) < 0.00001);
    ok, inv = inverse_lengyel(m);
    assert(ok);
    product = multiply(inv, m);
    for i: 0..15 assert(abs(product.floats[i] - Matrix4_Identity.floats[i]) < 0.000001);

    a := Matrix3.{ 2, 1, 0, 0, 3, 1, 0, 0, 4 };
    Q, S, det := polar_decomp(a);
    reconstructed := multiply(Q, S);

    for i: 0..8 assert(abs(a.floats[i] - reconstructed.floats[i]) < 0.0001);

    orthogonal := multiply(transpose(Q), Q);
    for i: 0..8 assert(abs(orthogonal.floats[i] - Matrix3_Identity.floats[i]) < 0.0001);

    assert(abs(det - 24) < 0.001);
    projection := make_projection_matrix(PI / 2, 1, 1, 10);
    clip := multiply(projection, xyzw(0, 0, -1, 1));

    assert(abs(clip.z / clip.w + 1) < 0.000001);
    plane := normalized_plane_from_points(xyz(0), xyz(1, 0, 0), xyz(0, 1, 0));

    assert(abs(plane_dot(plane, xyz(0, 0, 2)) - 2) < 0.00001);
    t: G.Text_Input_State;

    G.set_input(*t, "héllo world");
    G.move_cursor_to_end(*t);
    G.move_cursor_left_by_word(*t);
    assert(t.insert_point == 7);
    G.backspace_from_cursor(*t);
    assert(t.text == "hélloworld");
    G.select_all(*t);
    assert(G.insert_text(*t, "replacement"));
    assert(t.text == "replacement");
    G.move_cursor_to_beginning(*t);
    G.delete_from_cursor(*t);
    assert(t.text == "eplacement");
    G.set_text(*t, "hé");
    G.move_cursor_to_end(*t);
    G.backspace_from_cursor(*t);
    assert(t.text == "h");
    print("extended numerics ok\n");
}
