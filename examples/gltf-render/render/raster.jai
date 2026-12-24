// Drawing: each triangle is projected to the screen and filled pixel by pixel, keeping the nearest
// surface in a depth buffer. Threads take a band of rows each, so they never write the same pixel.

Camera :: struct {
    eye: Vec3;
    target: Vec3;
    fov_y: float = 0.8; // radians
    near: float = 0.05; // nothing closer than this is drawn
}

// Looks at the middle of the scene from `angle` radians around it, far enough to see all of it.
frame_camera :: (scene: Scene, angle: float) -> Camera {
    middle := (scene.low + scene.high) * 0.5;
    radius := length(scene.high - scene.low) * 0.5;
    distance := radius * 2.1;
    offset := Vec3.{ sin(angle) * distance, distance * 0.55, cos(angle) * distance };

    // The near plane goes with the size of the scene, so that a tiny model is not cut away.
    return .{ eye = middle + offset, target = middle, near = radius * 0.01 };
}

// The picture as RGB8, with `threads` of 0 drawing on the calling thread. The pixels do not
// depend on the number of threads. Free the result with `free`.
render :: (scene: Scene, camera: Camera, width: s32, height: s32, threads := 0) -> Image {
    picture := make_image(width, height, .RGB8);
    depth := NewArray(cast(s64) width * height, float);

    defer array_free(depth);

    for *depth it.* = FLOAT32_MAX;

    projected := project(scene, camera, width, height);

    defer array_free(projected);

    bands := max(threads, 1);
    work := NewArray(bands, Band);

    defer array_free(work);

    for *work {
        it.* = .{
            scene = scene,
            projected = projected,
            picture = picture,
            depth = depth,
            first_row = cast(s32) (height * it_index / bands),
            end_row = cast(s32) (height * (it_index + 1) / bands),
        };
    }

    if threads > 0 {
        group: Thread_Group;

        group.logging = false;
        init(*group, cast(s32) threads, draw_band);
        start(*group);

        for *work add_work(*group, it);

        done := 0;

        while done < work.count {
            completed := get_completed_work(*group);
            done += completed.count;
            sleep_milliseconds(1);
        }

        shutdown(*group);
    } else {
        for *work draw_band(null, null, it);
    }

    return picture;
}

#scope_file

// A corner on screen. `inverse_w` is one over the distance along the view; attributes divided by
// the distance can be mixed linearly across the screen, and dividing by it again undoes that.
Corner :: struct {
    x, y: float;
    inverse_w: float;
    normal: Vec3; // divided by distance
    uv: Vec2; // divided by distance
}

Projected :: struct {
    corners: [3] Corner;
    material: s64;
}

// A vertex in clip space, before the division by `w`.
Clip_Vertex :: struct {
    position: Vec4;
    normal: Vec3;
    uv: Vec2;
}

Band :: struct {
    scene: Scene;
    projected: [] Projected;
    picture: Image;
    depth: [] float;
    first_row, end_row: s32;
}

project :: (scene: Scene, camera: Camera, width: s32, height: s32) -> [..] Projected {
    view := look_at_rh(Mat4, camera.eye, camera.target, Vec3.Y);
    lens := perspective_rh_zo(Mat4, camera.fov_y, cast(float) width / height, camera.near, camera.near * 100000);
    to_clip := lens * view;
    result: [..] Projected;

    for triangle: scene.triangles {
        input: [3] Clip_Vertex;

        for 0..2 {
            p := triangle.position[it];
            input[it] = .{ to_clip * Vec4.{ p.x, p.y, p.z, 1 }, triangle.normal[it], triangle.uv[it] };
        }

        // A triangle that reaches behind the eye is cut at the near plane, which leaves up to
        // four corners.
        clipped: [4] Clip_Vertex;
        count := 0;

        for i: 0..2 {
            a := input[i];
            b := input[(i + 1) % 3];
            a_inside := a.position.z >= 0;
            b_inside := b.position.z >= 0;

            if a_inside {
                clipped[count] = a;
                count += 1;
            }

            if a_inside != b_inside {
                t := a.position.z / (a.position.z - b.position.z);

                clipped[count] = .{
                    a.position + (b.position - a.position) * t,
                    a.normal + (b.normal - a.normal) * t,
                    a.uv + (b.uv - a.uv) * t,
                };
                count += 1;
            }
        }

        to_screen :: (v: Clip_Vertex, width: s32, height: s32) -> Corner {
            inverse_w := 1 / v.position.w;

            return .{
                x = (v.position.x * inverse_w * 0.5 + 0.5) * width,
                y = (0.5 - v.position.y * inverse_w * 0.5) * height,
                inverse_w = inverse_w,
                normal = v.normal * inverse_w,
                uv = v.uv * inverse_w,
            };
        }

        for 2..count - 1 {
            array_add(*result, .{
                .[to_screen(clipped[0], width, height), to_screen(clipped[it - 1], width, height), to_screen(clipped[it], width, height)],
                triangle.material,
            });
        }
    }

    return result;
}

draw_band :: (group: *Thread_Group, thread: *Thread, work: *void) -> Thread_Continue_Status {
    band := cast(*Band) work;
    width := band.picture.width;

    // The sky: darker towards the top.
    for y: band.first_row..band.end_row - 1 {
        t := cast(float) y / band.picture.height;

        for x: 0..width - 1 {
            store(band.picture, x, y, .{ 0.05 + 0.25 * t, 0.07 + 0.3 * t, 0.12 + 0.35 * t });
        }
    }

    for band.projected fill(band, it);

    return .CONTINUE;
}

// Twice the signed area of the triangle a, b, (x, y): its sign says which side of ab the point is.
edge :: inline (a: Corner, b: Corner, x: float, y: float) -> float {
    return (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
}

fill :: (band: *Band, triangle: Projected) {
    a, b, c := triangle.corners[0], triangle.corners[1], triangle.corners[2];
    area := edge(a, b, c.x, c.y);

    // Front faces turn anticlockwise seen from the front, which with y pointing down is negative.
    if area >= 0 return;

    width := band.picture.width;

    // A corner close to the near plane can land far beyond any integer: limit it as a float.
    inside :: (value: float, low: s32, high: s32) -> s32 {
        return cast(s32) clamp(value, cast(float) low, cast(float) high);
    }

    left := inside(floor(min(a.x, min(b.x, c.x))), 0, width);
    right := inside(ceil(max(a.x, max(b.x, c.x))), -1, width - 1);
    top := inside(floor(min(a.y, min(b.y, c.y))), band.first_row, band.end_row);
    bottom := inside(ceil(max(a.y, max(b.y, c.y))), band.first_row - 1, band.end_row - 1);
    material := *band.scene.materials[triangle.material];
    light := normalize(Vec3.{ 0.45, 0.8, 0.4 });

    for y: top..bottom {
        for x: left..right {
            px := x + 0.5;
            py := y + 0.5;
            wa := edge(b, c, px, py) / area;
            wb := edge(c, a, px, py) / area;
            wc := 1 - wa - wb;

            if wa < 0 || wb < 0 || wc < 0 continue;

            inverse_w := wa * a.inverse_w + wb * b.inverse_w + wc * c.inverse_w;
            distance := 1 / inverse_w;
            at := y * width + x;

            if distance >= band.depth[at] continue;

            band.depth[at] = distance;

            normal := normalize((a.normal * wa + b.normal * wb + c.normal * wc) * distance);
            color := material.color;

            if material.texture.pixels.count {
                uv := (a.uv * wa + b.uv * wb + c.uv * wc) * distance;
                color = color * sample(material.texture, uv);
            }

            diffuse := max(dot(normal, light), 0);
            // Light from the sky for surfaces that face up, so shadowed sides are not black.
            ambient := 0.12 + 0.1 * (normal.y * 0.5 + 0.5);

            store(band.picture, x, y, color * (ambient + diffuse * 0.85));
        }
    }
}

// The texel under `uv`, repeating outside 0 to 1, in linear light.
sample :: (texture: Image, uv: Vec2) -> Vec3 {
    x := cast(s64) ((uv.x - floor(uv.x)) * texture.width);
    y := cast(s64) ((uv.y - floor(uv.y)) * texture.height);

    x = min(x, texture.width - 1);
    y = min(y, texture.height - 1);

    at := (y * texture.width + x) * 4;
    result: Vec3;

    for 0..2 result[it] = pow(texture.pixels[at + it] / 255.0, 2.2);

    return result;
}

// Writes a linear colour as sRGB bytes.
store :: (picture: Image, x: s64, y: s64, color: Vec3) {
    at := (y * picture.width + x) * 3;

    for 0..2 {
        value := pow(clamp(color[it], 0, 1), 1 / 2.2);
        picture.pixels[at + it] = cast(u8) (value * 255 + 0.5);
    }
}
