// Meshes and textures made in code, so samples and tests need no files.

// A box of the given full size, centered on the origin, with per-face normals and uvs.
//
// ```jai
// mesh := make_box(Vec3.{ 2, 2, 2 });
// defer release_asset(*mesh);
// assert(mesh.vertices.count == 24 && mesh.indices.count == 36);
// ```
make_box :: (size: Vec3 = .{ 1, 1, 1 }) -> Mesh {
    mesh: Mesh;
    h := size * 0.5;

    Face :: struct {
        normal: Vec3;
        u: Vec3;
        v: Vec3;
    }

    faces :: Face.[
        .{ .{ 1, 0, 0 }, .{ 0, 0, -1 }, .{ 0, 1, 0 } },
        .{ .{ -1, 0, 0 }, .{ 0, 0, 1 }, .{ 0, 1, 0 } },
        .{ .{ 0, 1, 0 }, .{ 1, 0, 0 }, .{ 0, 0, -1 } },
        .{ .{ 0, -1, 0 }, .{ 1, 0, 0 }, .{ 0, 0, 1 } },
        .{ .{ 0, 0, 1 }, .{ 1, 0, 0 }, .{ 0, 1, 0 } },
        .{ .{ 0, 0, -1 }, .{ -1, 0, 0 }, .{ 0, 1, 0 } },
    ];

    for face: faces {
        base := cast(u32) mesh.vertices.count;

        for corner: 0..3 {
            su := ifx corner == 1 || corner == 2 then 1.0 else -1.0;
            sv := ifx corner >= 2 then 1.0 else -1.0;
            p := (face.normal + face.u * su + face.v * sv) * h;
            array_add(*mesh.vertices, .{ position = p, normal = face.normal, uv = .{ (su + 1) * 0.5, 1 - (sv + 1) * 0.5 } });
        }

        array_add(*mesh.indices, base, base + 1, base + 2, base, base + 2, base + 3);
    }

    compute_tangents(*mesh);
    compute_bounds(*mesh);

    return mesh;
}

// A UV sphere.
//
// ```jai
// mesh := make_sphere(1, 16, 8);
// defer release_asset(*mesh);
// assert(approx_equal(mesh.radius, 1, 0.0001));
// ```
make_sphere :: (radius: float = 0.5, segments: s32 = 32, rings: s32 = 16) -> Mesh {
    mesh: Mesh;

    for ring: 0..rings {
        v := cast(float) ring / rings;
        phi := v * PI;
        sp, cp := dsincos(phi);

        for segment: 0..segments {
            u := cast(float) segment / segments;
            theta := u * TAU;
            st, ct := dsincos(theta);
            n := Vec3.{ sp * ct, cp, sp * st };

            array_add(*mesh.vertices, .{ position = n * radius, normal = n, uv = .{ u, v } });
        }
    }

    stride := cast(u32) segments + 1;

    for ring: 0..rings - 1 for segment : 0..segments - 1 {
        a := cast(u32) ring * stride + cast(u32) segment;
        b := a + stride;
        array_add(*mesh.indices, a, a + 1, b, a + 1, b + 1, b);
    }

    compute_tangents(*mesh);
    compute_bounds(*mesh);

    return mesh;
}

// A flat square on the xz plane facing up, `size` across, with `tiles` uv repeats.
make_plane :: (size: float = 10, tiles: float = 1, subdivisions: s32 = 1) -> Mesh {
    mesh: Mesh;
    n := max(subdivisions, 1);

    for z: 0..n for x : 0..n {
        u := cast(float) x / n;
        v := cast(float) z / n;
        array_add(*mesh.vertices, .{ position = .{ (u - 0.5) * size, 0, (v - 0.5) * size }, normal = .{ 0, 1, 0 }, uv = .{ u * tiles, v * tiles } });
    }

    stride := cast(u32) n + 1;

    for z: 0..n - 1 for x : 0..n - 1 {
        a := cast(u32) z * stride + cast(u32) x;
        b := a + stride;
        array_add(*mesh.indices, a, b, a + 1, a + 1, b, b + 1);
    }

    compute_tangents(*mesh);
    compute_bounds(*mesh);

    return mesh;
}

// A capsule along y: a cylinder of `height` between two hemispheres of `radius`.
make_capsule :: (radius: float = 0.5, height: float = 1, segments: s32 = 24, rings: s32 = 8) -> Mesh {
    mesh: Mesh;
    half := height * 0.5;
    total_rings := rings * 2 + 1;

    for ring: 0..total_rings {
        // The top hemisphere's rings, then the bottom's; the seam row is duplicated at the equator.
        top := ring <= rings;
        k := ifx top then ring else ring - 1;
        phi := cast(float) k / (rings * 2) * PI;
        sp, cp := dsincos(phi);
        offset := ifx top then half else -half;

        for segment: 0..segments {
            u := cast(float) segment / segments;
            st, ct := dsincos(u * TAU);
            n := Vec3.{ sp * ct, cp, sp * st };
            p := n * radius + Vec3.{ 0, offset, 0 };
            v := 1 - (p.y + half + radius) / (height + 2 * radius);

            array_add(*mesh.vertices, .{ position = p, normal = n, uv = .{ u, v } });
        }
    }

    stride := cast(u32) segments + 1;

    for ring: 0..total_rings - 1 for segment : 0..segments - 1 {
        a := cast(u32) ring * stride + cast(u32) segment;
        b := a + stride;
        array_add(*mesh.indices, a, a + 1, b, a + 1, b + 1, b);
    }

    compute_tangents(*mesh);
    compute_bounds(*mesh);

    return mesh;
}

// A cylinder along y with caps.
make_cylinder :: (radius: float = 0.5, height: float = 1, segments: s32 = 32) -> Mesh {
    mesh: Mesh;
    half := height * 0.5;

    for side: 0..1 for segment : 0..segments {
        u := cast(float) segment / segments;
        s, c := dsincos(u * TAU);
        y := ifx side == 0 then -half else half;
        array_add(*mesh.vertices, .{ position = .{ c * radius, y, s * radius }, normal = .{ c, 0, s }, uv = .{ u, 1 - cast(float) side } });
    }

    stride := cast(u32) segments + 1;

    for segment: 0..segments - 1 {
        a := cast(u32) segment;
        b := a + stride;
        array_add(*mesh.indices, a, b, a + 1, a + 1, b, b + 1);
    }

    for cap: 0..1 {
        y := ifx cap == 0 then -half else half;
        normal := Vec3.{ 0, ifx cap == 0 then -1.0 else 1.0, 0 };
        center := cast(u32) mesh.vertices.count;

        array_add(*mesh.vertices, .{ position = .{ 0, y, 0 }, normal = normal, uv = .{ 0.5, 0.5 } });

        for segment: 0..segments {
            u := cast(float) segment / segments;
            s, c := dsincos(u * TAU);
            array_add(*mesh.vertices, .{ position = .{ c * radius, y, s * radius }, normal = normal, uv = .{ 0.5 + c * 0.5, 0.5 + s * 0.5 } });
        }

        for segment: 0..segments - 1 {
            a := center + 1 + cast(u32) segment;
            if cap == 0 array_add(*mesh.indices, center, a, a + 1);
            else array_add(*mesh.indices, center, a + 1, a);
        }
    }

    compute_tangents(*mesh);
    compute_bounds(*mesh);

    return mesh;
}

// A torus around y.
make_torus :: (radius: float = 0.5, tube: float = 0.18, segments: s32 = 48, sides: s32 = 16) -> Mesh {
    mesh: Mesh;

    for i: 0..segments {
        u := cast(float) i / segments;
        su, cu := dsincos(u * TAU);

        for j: 0..sides {
            v := cast(float) j / sides;
            sv, cv := dsincos(v * TAU);
            center := Vec3.{ cu * radius, 0, su * radius };
            n := Vec3.{ cu * cv, sv, su * cv };

            array_add(*mesh.vertices, .{ position = center + n * tube, normal = n, uv = .{ u, v } });
        }
    }

    stride := cast(u32) sides + 1;

    for i: 0..segments - 1 for j : 0..sides - 1 {
        a := cast(u32) i * stride + cast(u32) j;
        b := a + stride;
        array_add(*mesh.indices, a, a + 1, b, a + 1, b + 1, b);
    }

    compute_tangents(*mesh);
    compute_bounds(*mesh);

    return mesh;
}

// Rolling hills from value noise: a `cells` by `cells` grid `size` across, up to `height` tall.
// The same seed gives the same terrain everywhere (the physics heightfield can be built from it).
make_terrain :: (size: float = 64, cells: s32 = 64, height: float = 4, seed: u32 = 1) -> Mesh, heights: [] float {
    mesh: Mesh;
    noise := Noise_Module.make_noise(seed);
    n := cells + 1;
    heights := NewArray(n * n, float);

    for z: 0..cells for x : 0..cells {
        fx := cast(float) x / cells;
        fz := cast(float) z / cells;
        h := (Noise_Module.fbm(*noise, Vec2.{ fx * 4, fz * 4 }, .{ octaves = 4 }, .VALUE) * 0.5 + 0.5) * height;

        heights[z * n + x] = h;
        array_add(*mesh.vertices, .{ position = .{ (fx - 0.5) * size, h, (fz - 0.5) * size }, uv = .{ fx * 8, fz * 8 } });
    }

    // Normals from central differences.
    step := size / cells;

    for z: 0..cells for x : 0..cells {
        l := heights[z * n + max(x - 1, 0)];
        r := heights[z * n + min(x + 1, cells)];
        d := heights[max(z - 1, 0) * n + x];
        u := heights[min(z + 1, cells) * n + x];

        mesh.vertices[z * n + x].normal = normalize(Vec3.{ l - r, 2 * step, d - u });
    }

    stride := cast(u32) n;

    for z: 0..cells - 1 for x : 0..cells - 1 {
        a := cast(u32) (z * n + x);
        b := a + stride;
        array_add(*mesh.indices, a, b, a + 1, a + 1, b, b + 1);
    }

    compute_tangents(*mesh);
    compute_bounds(*mesh);

    return mesh, heights;
}

// A checkerboard texture.
//
// ```jai
// t := make_checker(64, 8, rgba8(255, 255, 255), rgba8(0, 0, 0));
// defer release_asset(*t);
// assert(t.pixels.count == 64 * 64 * 4 && t.pixels[0] == 255);
// ```
make_checker :: (size: s32 = 256, cells: s32 = 8, a: [4] u8 = .[200, 200, 205, 255], b: [4] u8 = .[90, 92, 100, 255]) -> Texture {
    texture: Texture;
    texture.width = size;
    texture.height = size;
    texture.format = .RGBA8_SRGB;
    array_resize(*texture.pixels, size * size * 4, initialize = false);

    cell := max(size / max(cells, 1), 1);

    for y: 0..size - 1 for x : 0..size - 1 {
        c := ifx ((x / cell) + (y / cell)) % 2 == 0 then a else b;
        memcpy(texture.pixels.data + (y * size + x) * 4, c.data, 4);
    }

    return texture;
}

// A single-colour 1x1 texture.
make_solid :: (color: [4] u8, format := Texture_Format.RGBA8_SRGB) -> Texture {
    texture: Texture;
    texture.width = 1;
    texture.height = 1;
    texture.format = format;
    texture.mipmaps = false;
    array_add(*texture.pixels, color[0], color[1], color[2], color[3]);

    return texture;
}

// A tangent-space normal map of noise bumps, for samples that want surface detail.
make_bump_normals :: (size: s32 = 256, strength: float = 1, seed: u32 = 7) -> Texture {
    texture: Texture;
    texture.width = size;
    texture.height = size;
    texture.format = .RGBA8;
    array_resize(*texture.pixels, size * size * 4, initialize = false);

    noise := Noise_Module.make_noise(seed);

    // Eight noise cells across, tiled, so the texture wraps without a seam.
    height :: (noise: *Noise_Module.Noise, x: s32, y: s32, size: s32) -> float {
        p := Vec2.{ cast(float) x / size * 8, cast(float) y / size * 8 };
        return Noise_Module.fbm_tiled(noise, p, .{ 8, 8 }, .{ octaves = 4 }, .VALUE) * 0.5 + 0.5;
    }

    for y: 0..size - 1 for x : 0..size - 1 {
        dx := (height(*noise, (x + 1) % size, y, size) - height(*noise, (x + size - 1) % size, y, size)) * strength * 4;
        dy := (height(*noise, x, (y + 1) % size, size) - height(*noise, x, (y + size - 1) % size, size)) * strength * 4;
        n := normalize(Vec3.{ -dx, -dy, 1 });
        p := texture.pixels.data + (y * size + x) * 4;
        p[0] = Pack.pack_unorm8(n.x * 0.5 + 0.5);
        p[1] = Pack.pack_unorm8(n.y * 0.5 + 0.5);
        p[2] = Pack.pack_unorm8(n.z * 0.5 + 0.5);
        p[3] = 255;
    }

    return texture;
}

// Four bytes from 0-255 channels, for the texture makers.
rgba8 :: (r: u8, g: u8, b: u8, a: u8 = 255) -> [4] u8 {
    result: [4] u8 = .[r, g, b, a];
    return result;
}

// A short tone (sine with a decay), for samples that want a sound without files.
make_tone :: (frequency: float = 440, seconds: float = 0.25, sample_rate: s32 = 48000) -> Audio_Clip {
    clip: Audio_Clip;
    clip.sample_rate = sample_rate;
    clip.channels = 1;
    n := cast(s64) (seconds * sample_rate);

    array_resize(*clip.samples, n, initialize = false);

    for i: 0..n - 1 {
        t := cast(float) i / sample_rate;
        envelope := (1 - t / seconds);
        clip.samples[i] = dsin(t * frequency * TAU) * envelope * envelope * 0.6;
    }

    return clip;
}
