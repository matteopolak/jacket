// Translated from glam's tests (github.com/bitshifter/glam-rs, MIT OR Apache-2.0; license texts in
// ../LICENSE-glam-MIT and ../LICENSE-glam-APACHE), adapted to this API.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Math";

CAM_EPS :: 1.0e-5;

Axes :: struct {
    forward: Vec3;
    right: Vec3;
    up: Vec3;
}

// Y up with -Z forward (OpenGL, Godot, Bevy); Y up with +Z forward (Direct3D, Unity); Z up with
// +Y forward (Blender); Z up with +X forward (Unreal); glTF's +Z forward with -X right.
RH_Y_UP :: Axes.{ Vec3.{ 0, 0, -1 }, Vec3.{ 1, 0, 0 }, Vec3.{ 0, 1, 0 } };
LH_Y_UP :: Axes.{ Vec3.{ 0, 0, 1 }, Vec3.{ 1, 0, 0 }, Vec3.{ 0, 1, 0 } };
RH_Z_UP :: Axes.{ Vec3.{ 0, 1, 0 }, Vec3.{ 1, 0, 0 }, Vec3.{ 0, 0, 1 } };
LH_Z_UP :: Axes.{ Vec3.{ 1, 0, 0 }, Vec3.{ 0, 1, 0 }, Vec3.{ 0, 0, 1 } };
GLTF :: Axes.{ Vec3.{ 0, 0, 1 }, Vec3.{ -1, 0, 0 }, Vec3.{ 0, 1, 0 } };

// +1 when forward maps to +Z in view space (left-handed axes), -1 for right-handed ones.
handedness :: (axes: Axes) -> float {
    return ifx dot(axes.right, cross(axes.up, axes.forward)) > 0 then 1.0 else -1.0;
}

// A view at the origin maps right to +X, up to +Y and forward to +Z or -Z.
check_view :: (axes: Axes, view: Mat4, what: string) {
    z := handedness(axes) * 5;

    expect(approx_equal(transform_point(view, axes.right * 5), Vec3.{ 5, 0, 0 }, CAM_EPS), tprint("% right", what));
    expect(approx_equal(transform_point(view, axes.up * 5), Vec3.{ 0, 5, 0 }, CAM_EPS), tprint("% up", what));
    expect(approx_equal(transform_point(view, axes.forward * 5), Vec3.{ 0, 0, z }, CAM_EPS), tprint("% forward", what));
    expect(approx_equal(transform_point(view, -axes.forward * 5), Vec3.{ 0, 0, -z }, CAM_EPS), tprint("% behind", what));
    expect(approx_equal(transform_point(view, Vec3.ZERO), Vec3.ZERO, CAM_EPS), tprint("% eye", what));
}

right_handed_views :: () {
    for axes: Axes.[RH_Y_UP, RH_Z_UP, GLTF] {
        if handedness(axes) > 0 continue;

        check_view(axes, look_at_rh(Mat4, Vec3.ZERO, axes.forward * 5, axes.up), "look_at_rh");
        check_view(axes, look_to_rh(Mat4, Vec3.ZERO, axes.forward, axes.up), "look_to_rh");
        check_view(axes, convert(Mat4, look_at_rh(Affine3, Vec3.ZERO, axes.forward * 5, axes.up)), "look_at_rh Affine3");
        check_view(axes, convert(Mat4, look_to_rh(Affine3, Vec3.ZERO, axes.forward, axes.up)), "look_to_rh Affine3");
    }
} @test

left_handed_views :: () {
    for axes: Axes.[LH_Y_UP, LH_Z_UP] {
        check_view(axes, look_at_lh(Mat4, Vec3.ZERO, axes.forward * 5, axes.up), "look_at_lh");
        check_view(axes, look_to_lh(Mat4, Vec3.ZERO, axes.forward, axes.up), "look_to_lh");
        check_view(axes, convert(Mat4, look_at_lh(Affine3, Vec3.ZERO, axes.forward * 5, axes.up)), "look_at_lh Affine3");
    }
} @test

// Forward lands in the middle, right goes right and up goes up; near and far land on the depth
// range ends.
check_pipeline :: (axes: Axes, view: Mat4, proj: Mat4, near_depth: float, far_depth: float, what: string) {
    clip := proj * view;
    centre := project_point(clip, axes.forward * 5);

    expect(abs(centre.x) < CAM_EPS && abs(centre.y) < CAM_EPS, tprint("% centre: %", what, centre));
    expect(project_point(clip, axes.forward * 5 + axes.right).x > 0, tprint("% right", what));
    expect(project_point(clip, axes.forward * 5 - axes.right).x < 0, tprint("% left", what));
    expect(project_point(clip, axes.forward * 5 + axes.up).y > 0, tprint("% up", what));
    expect(project_point(clip, axes.forward * 5 - axes.up).y < 0, tprint("% down", what));

    expect(approx_equal(project_point(clip, axes.forward).z, near_depth, CAM_EPS), tprint("% near: %", what, project_point(clip, axes.forward)));
    expect(approx_equal(project_point(clip, axes.forward * 10).z, far_depth, CAM_EPS), tprint("% far: %", what, project_point(clip, axes.forward * 10)));
}

pipelines :: () {
    fov := radians(cast(float) 90.0);

    for axes: Axes.[RH_Y_UP, RH_Z_UP, GLTF] {
        view := look_to_rh(Mat4, Vec3.ZERO, axes.forward, axes.up);

        check_pipeline(axes, view, perspective_rh_zo(Mat4, fov, 1, 1, 10), 0, 1, "rh_zo");
        check_pipeline(axes, view, perspective_rh_no(Mat4, fov, 1, 1, 10), -1, 1, "rh_no");
        check_pipeline(axes, view, orthographic_rh_zo(Mat4, -5, 5, -5, 5, 1, 10), 0, 1, "orthographic_rh_zo");
        check_pipeline(axes, view, orthographic_rh_no(Mat4, -5, 5, -5, 5, 1, 10), -1, 1, "orthographic_rh_no");

        // Reverse depth: the near plane lands on 1 and infinity on 0.
        reverse := perspective_infinite_reverse_rh_zo(Mat4, fov, 1, 1);

        expect(approx_equal(project_point(reverse * view, axes.forward).z, 1, CAM_EPS), "reverse rh near");
        expect(project_point(reverse * view, axes.forward * 1.0e6).z < 1.0e-5, "reverse rh far");
    }

    for axes: Axes.[LH_Y_UP, LH_Z_UP] {
        view := look_to_lh(Mat4, Vec3.ZERO, axes.forward, axes.up);

        check_pipeline(axes, view, perspective_lh_zo(Mat4, fov, 1, 1, 10), 0, 1, "lh_zo");
        check_pipeline(axes, view, perspective_lh_no(Mat4, fov, 1, 1, 10), -1, 1, "lh_no");
        check_pipeline(axes, view, orthographic_lh_zo(Mat4, -5, 5, -5, 5, 1, 10), 0, 1, "orthographic_lh_zo");
        check_pipeline(axes, view, orthographic_lh_no(Mat4, -5, 5, -5, 5, 1, 10), -1, 1, "orthographic_lh_no");

        reverse := perspective_infinite_reverse_lh_zo(Mat4, fov, 1, 1);

        expect(approx_equal(project_point(reverse * view, axes.forward).z, 1, CAM_EPS), "reverse lh near");
    }
} @test

projections_of_known_points :: () {
    fov := radians(cast(float) 90.0);
    p := perspective_rh_no(Mat4, fov, 2, 5, 15);

    expect(approx_equal(p * Vec4.{ 5, 5, -15, 1 }, Vec4.{ 2.5, 5, 15, 15 }, CAM_EPS), tprint("rh_no: %", p * Vec4.{ 5, 5, -15, 1 }));
    p = perspective_rh_zo(Mat4, fov, 2, 5, 15);
    expect(approx_equal(p * Vec4.{ 5, 5, -15, 1 }, Vec4.{ 2.5, 5, 15, 15 }, CAM_EPS), tprint("rh_zo: %", p * Vec4.{ 5, 5, -15, 1 }));

    // Asymmetric bounds, so the translation terms show.
    o := orthographic_rh_no(Mat4, 0, 10, 0, 10, 1, 10);

    expect(approx_equal(o * Vec4.{ 0, 0, -1, 1 }, Vec4.{ -1, -1, -1, 1 }, CAM_EPS) && approx_equal(o * Vec4.{ 10, 10, -10, 1 }, Vec4.ONE, CAM_EPS), "orthographic_rh_no");
    o = orthographic_rh_zo(Mat4, 0, 10, 0, 10, 1, 10);
    expect(approx_equal(o * Vec4.{ 0, 0, -1, 1 }, Vec4.{ -1, -1, 0, 1 }, CAM_EPS) && approx_equal(o * Vec4.{ 10, 10, -10, 1 }, Vec4.ONE, CAM_EPS), "orthographic_rh_zo");

    l := perspective_lh_no(Mat4, fov, 2, 5, 15);

    expect(approx_equal(l * Vec4.{ 0, 0, 5, 1 }, Vec4.{ 0, 0, -5, 5 }, CAM_EPS), tprint("lh_no near: %", l * Vec4.{ 0, 0, 5, 1 }));
    expect(approx_equal(l * Vec4.{ 0, 0, 15, 1 }, Vec4.{ 0, 0, 15, 15 }, CAM_EPS), tprint("lh_no far: %", l * Vec4.{ 0, 0, 15, 1 }));
} @test
