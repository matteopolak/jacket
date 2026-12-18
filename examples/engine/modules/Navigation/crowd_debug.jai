// Debug drawing of the crowd.

// Appends lines showing the crowd, as chosen by `flags` (PATHS, AGENTS, OBSTACLES).
//
// ```jai
// debug_crowd(crowd, *lines, .AGENTS | .PATHS);
// ```
debug_crowd :: (crowd: *Nav_Crowd, lines: *[..] Nav_Line, flags: Nav_Debug_Flags) {
    mesh := crowd.mesh;
    lift := Vec3.{ 0, 0.06, 0 };

    for *a: crowd.agents {
        if !a.active continue;

        if flags & .AGENTS {
            color := Color.{ 0.3, 0.9, 0.4, 1 };
            if a.status == .ARRIVED color = .{ 0.6, 0.6, 0.65, 1 };
            else if a.status == .UNREACHABLE || a.status == .LOST color = .{ 1, 0.3, 0.3, 1 };
            else if a.status == .OFF_MESH color = .{ 0.9, 0.4, 1, 1 };

            debug_circle(lines, a.position + lift, a.params.radius, color);
            top := a.position + Vec3.{ 0, a.params.height, 0 };

            array_add(lines, .{ a.position + lift, top, color });
            debug_circle(lines, top, a.params.radius, color);

            mid := a.position + Vec3.{ 0, 0.3, 0 };

            array_add(lines, .{ mid, mid + a.desired_velocity * 0.5, .{ 0.3, 0.5, 1, 1 } });
            array_add(lines, .{ mid + Vec3.{ 0, 0.02, 0 }, mid + Vec3.{ 0, 0.02, 0 } + a.steered_velocity * 0.5, .{ 1, 0.9, 0.2, 1 } });
            array_add(lines, .{ mid + Vec3.{ 0, 0.04, 0 }, mid + Vec3.{ 0, 0.04, 0 } + a.velocity * 0.5, .{ 0.3, 1, 0.3, 1 } });
        }

        if flags & .PATHS && a.has_target && a.corridor.count > 0 {
            previous := a.position + lift;

            for poly: a.corridor {
                at := mesh.polys[poly].center + lift;
                array_add(lines, .{ previous, at, .{ 0.2, 0.9, 0.9, 1 } });
                previous = at;
            }

            previous = a.position + lift * 2;

            for k: 1..a.corner_count - 1 {
                array_add(lines, .{ previous, a.corners[k].position + lift * 2, .{ 1, 1, 1, 1 } });
                previous = a.corners[k].position + lift * 2;
            }

            debug_circle(lines, a.target + lift, 0.25, .{ 1, 0.8, 0.2, 1 });
        }
    }

    if flags & .OBSTACLES {
        for *o: crowd.obstacles {
            if !o.active continue;

            color := Color.{ 1, 0.5, 0.15, 1 };
            top := Vec3.{ 0, o.height, 0 };

            if o.shape == .CYLINDER {
                debug_circle(lines, o.position, o.radius, color);
                debug_circle(lines, o.position + top, o.radius, color);
            } else {
                s, c := dsincos(o.yaw);
                corners: [4] Vec3;

                for k: 0..3 {
                    lx := ifx k & 1 then o.half.x else -o.half.x;
                    lz := ifx k & 2 then o.half.y else -o.half.y;
                    corners[k] = o.position + Vec3.{ lx * c - lz * s, 0, lx * s + lz * c };
                }

                order := int.[0, 1, 3, 2];

                for k: 0..3 {
                    p := corners[order[k]];
                    q := corners[order[(k + 1) % 4]];

                    array_add(lines, .{ p, q, color });
                    array_add(lines, .{ p + top, q + top, color });
                    array_add(lines, .{ p, p + top, color });
                }
            }
        }
    }
}
