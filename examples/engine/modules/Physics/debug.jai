// Debug drawing: the world as colored line segments the renderer can draw.

// One line of debug geometry.
Physics_Line :: struct {
    a: Vec3;
    b: Vec3;
    color: Color;
}

// What `debug_draw` draws.
Debug_Flags :: enum_flags u32 {
    SHAPES;
    CONTACTS;
    JOINTS;
    AABBS;
    BROADPHASE;
    CENTERS;
}

// Appends lines showing the world: shape wireframes (static grey, kinematic blue, dynamic green,
// sensors yellow, sleeping bodies dimmed), contact points with normals, joints, boxes, the broadphase
// tree and centers of mass, as chosen by `flags`.
//
// ```jai
// lines: [..] Physics_Line;
// debug_draw(world, *lines, .SHAPES | .CONTACTS);
// ```
debug_draw :: (world: *Physics_World, lines: *[..] Physics_Line, flags: Debug_Flags = .SHAPES | .CONTACTS | .JOINTS) {
    s := *world.bodies;

    for i: 0..s.id.count - 1 {
        color := Color.{ 0.2, 1, 0.3, 1 };
        if s.kind[i] == .STATIC color = .{ 0.55, 0.55, 0.6, 1 };
        else if s.kind[i] == .KINEMATIC color = .{ 0.3, 0.5, 1, 1 };
        if s.flags[i] & .SENSOR color = .{ 1, 0.9, 0.2, 1 };
        if s.flags[i] & .ASLEEP color = .{ color.r * 0.4, color.g * 0.4, color.b * 0.4, 1 };

        if flags & .SHAPES debug_shape(lines, get_shape(world, s.shape[i]), s.origin[i], s.rot[i], color);
        if flags & .AABBS debug_box(lines, s.box[i], .{ 0, 0.8, 0.9, 1 });

        if flags & .CENTERS {
            p := s.com[i];
            line(lines, p - Vec3.{ 0.1, 0, 0 }, p + Vec3.{ 0.1, 0, 0 }, .{ 1, 1, 1, 1 });
            line(lines, p - Vec3.{ 0, 0.1, 0 }, p + Vec3.{ 0, 0.1, 0 }, .{ 1, 1, 1, 1 });
            line(lines, p - Vec3.{ 0, 0, 0.1 }, p + Vec3.{ 0, 0, 0.1 }, .{ 1, 1, 1, 1 });
        }
    }

    if flags & .CONTACTS {
        for m: world.manifolds for k : 0..m.count - 1 {
            p := m.points[k].position;
            hot := ifx m.points[k].separation <= TOUCH_DISTANCE then Color.{ 1, 0.2, 0.2, 1 } else Color.{ 0.9, 0.6, 0.2, 1 };

            line(lines, p - Vec3.{ 0.03, 0, 0 }, p + Vec3.{ 0.03, 0, 0 }, hot);
            line(lines, p - Vec3.{ 0, 0.03, 0 }, p + Vec3.{ 0, 0.03, 0 }, hot);
            line(lines, p, p + m.normal * 0.25, .{ 1, 0.3, 0.3, 1 });
        }
    }

    if flags & .JOINTS {
        for *j: world.joints {
            ia := dense_index(world, j.a);
            ib := dense_index(world, j.b);
            pa := s.origin[ia] + s.rot[ia] * j.local_a;
            pb := s.origin[ib] + s.rot[ib] * j.local_b;
            col := Color.{ 1, 0.2, 1, 1 };

            line(lines, s.com[ia], pa, col);
            line(lines, pa, pb, col);
            line(lines, pb, s.com[ib], col);

            if j.type == .HINGE || j.type == .SLIDER {
                axis := s.rot[ia] * j.axis_a * 0.3;
                line(lines, pa - axis, pa + axis, .{ 1, 1, 0.2, 1 });
            }
        }
    }

    if flags & .BROADPHASE {
        draw_node :: (box: Aabb3, leaf: bool, data: *void) {
            debug_box(cast(*[..] Physics_Line) data, box, ifx leaf then Color.{ 1, 0.5, 0, 1 } else Color.{ 0.6, 0.3, 0, 1 });
        }

        visit_boxes(*world.tree, draw_node, lines);
    }
}

#scope_module

// Appends one line.
line :: (lines: *[..] Physics_Line, a: Vec3, b: Vec3, color: Color) {
    array_add(lines, Physics_Line.{ a, b, color });
}

// The twelve edges of a box.
debug_box :: (lines: *[..] Physics_Line, box: Aabb3, color: Color) {
    for i: 0..7 {
        p := Vec3.{
            ifx i & 1 then box.max.x else box.min.x,
            ifx i & 2 then box.max.y else box.min.y,
            ifx i & 4 then box.max.z else box.min.z,
        };

        for axis: 0..2 {
            bit := 1 << cast(u32) axis;
            if i & bit == 0 {
                q := p;
                q.e[axis] = ifx axis == 0 then box.max.x else ifx axis == 1 then box.max.y else box.max.z;
                line(lines, p, q, color);
            }
        }
    }
}

// A circle of 16 segments in the plane spanned by unit vectors `u` and `v`.
debug_circle :: (lines: *[..] Physics_Line, center: Vec3, u: Vec3, v: Vec3, radius: float, color: Color) {
    prev := center + u * radius;

    for k: 1..16 {
        s, c := dsincos(cast(float) k * (TAU / 16));
        p := center + (u * c + v * s) * radius;
        line(lines, prev, p, color);
        prev = p;
    }
}

// The wireframe of a placed shape.
debug_shape :: (lines: *[..] Physics_Line, shape: *Shape, pos: Vec3, rot: Quat, color: Color) {
    x := rot * .{ 1, 0, 0 };
    y := rot * .{ 0, 1, 0 };
    z := rot * .{ 0, 0, 1 };

    if shape.type == {
        case .SPHERE;
            debug_circle(lines, pos, x, y, shape.radius, color);
            debug_circle(lines, pos, y, z, shape.radius, color);
            debug_circle(lines, pos, z, x, shape.radius, color);
        case .CAPSULE;
            top := pos + y * shape.half_height;
            bottom := pos - y * shape.half_height;

            debug_circle(lines, top, x, z, shape.radius, color);
            debug_circle(lines, bottom, x, z, shape.radius, color);
            debug_circle(lines, top, x, y, shape.radius, color);
            debug_circle(lines, top, z, y, shape.radius, color);
            debug_circle(lines, bottom, x, y, shape.radius, color);
            debug_circle(lines, bottom, z, y, shape.radius, color);
            for d: Vec3.[x, -x, z, -z] line(lines, top + d * shape.radius, bottom + d * shape.radius, color);
        case .BOX; #through;
        case .HULL;
            for e: shape.poly.edges {
                line(lines, pos + rot * shape.poly.verts[e.a], pos + rot * shape.poly.verts[e.b], color);
            }
        case .MESH;
            for t: 0..shape.mesh.tri_a.count - 1 {
                a := pos + rot * shape.mesh.verts[shape.mesh.tri_a[t]];
                b := pos + rot * shape.mesh.verts[shape.mesh.tri_b[t]];
                c := pos + rot * shape.mesh.verts[shape.mesh.tri_c[t]];

                line(lines, a, b, color);
                line(lines, b, c, color);
                line(lines, c, a, color);
            }
        case .HEIGHTFIELD;
            h := *shape.height;

            for iz: 0..h.nz - 1 for ix : 0..h.nx - 1 {
                p := pos + rot * .{ ix * h.cell, h.heights[iz * h.nx + ix], iz * h.cell };

                if ix + 1 < h.nx {
                    q := pos + rot * .{ (ix + 1) * h.cell, h.heights[iz * h.nx + ix + 1], iz * h.cell };
                    line(lines, p, q, color);
                }

                if iz + 1 < h.nz {
                    q := pos + rot * .{ ix * h.cell, h.heights[(iz + 1) * h.nx + ix], (iz + 1) * h.cell };
                    line(lines, p, q, color);
                }
            }
        case .COMPOUND;
            for c: shape.children {
                debug_shape(lines, c.shape, pos + rot * c.position, rot * c.rotation, color);
            }
    }
}
