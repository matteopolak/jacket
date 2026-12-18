// Collects this frame's sprites, text and debug lines into the buffers the sprite and line passes
// draw. Sprites in the world are drawn with the scene (depth-tested); screen-space sprites and all
// text are drawn over the finished image. Screen-space positions count from the view's `ui_origin`.

gather_overlay :: (r: *Renderer, game: *Game) {
    profile_zone("gather overlay");

    array_reset_keeping_memory(*r.line_vertices);
    array_reset_keeping_memory(*r.sprites);

    if r.settings.debug_lines {
        for game.debug.lines {
            array_add(*r.line_vertices, .{ .{ it.a.x, it.a.y, it.a.z, 1 }, it.color });
            array_add(*r.line_vertices, .{ .{ it.b.x, it.b.y, it.b.z, 1 }, it.color });
        }
    }

    // Sprites, ordered by layer, then entity, world ones first.
    Keyed :: struct {
        key: s64;
        sprite: Gpu_Sprite;
    }

    world_sprites: [..] Keyed;
    screen_sprites: [..] Keyed;

    world_sprites.allocator = frame_allocator(r.frame_memory);
    screen_sprites.allocator = frame_allocator(r.frame_memory);

    q := query(*game.world, .[Sprite, World_Matrix]);

    for view: q {
        sprites := column(view, Sprite);
        matrices := column(view, World_Matrix);
        ids := entities(view);

        for s, i: sprites {
            t := matrices[i].transform;
            layer := texture_layer(*r.scene, s.texture);

            if !is_valid(s.texture) layer = 0;
            if layer == NO_TEXTURE continue;

            g: Gpu_Sprite;
            uv := s.region;

            if s.flip_x {
                uv.x += uv.z;
                uv.z = -uv.z;
            }

            if s.flip_y {
                uv.y += uv.w;
                uv.w = -uv.w;
            }

            g.uv = uv;
            g.color = s.color;
            texture := get(*game.assets.textures, s.texture);
            nearest := texture && texture.nearest;

            g.params = .[layer, (ifx nearest then cast(u32) SPRITE_NEAREST else 0) | (ifx s.screen_space then screen_flags(r) else 0), 0, 0];

            size := Vec2.{ s.size.x * t.scale.x, s.size.y * t.scale.y };
            ax := t.rotation * .{ size.x, 0, 0 };
            ay := t.rotation * .{ 0, size.y, 0 };

            if s.screen_space {
                // Pixels, y down: the quad's "up" axis points down the screen.
                ay = -ay;
            }

            origin := t.position - ax * s.pivot.x - ay * s.pivot.y;
            if s.screen_space origin += .{ r.frame_ui_origin.x, r.frame_ui_origin.y, 0 };

            g.origin = .{ origin.x, origin.y, origin.z, 0 };
            g.axis_x = .{ ax.x, ax.y, ax.z, 0 };
            g.axis_y = .{ ay.x, ay.y, ay.z, 0 };

            key := ((cast(s64) s.layer) << 32) | ids[i].index;

            array_add(ifx s.screen_space then *screen_sprites else *world_sprites, .{ key, g });
        }
    }

    sort_keyed :: (list: *[..] Keyed) {
        for i: 1..list.count - 1 {
            value := list.*[i];
            j := i - 1;

            while j >= 0 && list.*[j].key > value.key {
                list.*[j + 1] = list.*[j];
                j -= 1;
            }

            list.*[j + 1] = value;
        }
    }

    sort_keyed(*world_sprites);
    sort_keyed(*screen_sprites);

    for world_sprites array_add(*r.sprites, it.sprite);

    r.world_sprite_count = cast(s32) r.sprites.count;
    for screen_sprites array_add(*r.sprites, it.sprite);

    // Text labels and debug text: screen space, from their projected position when in the world.
    vp := r.frame_view_proj;
    width := r.frame.screen.x;
    height := r.frame.screen.y;

    q2 := query(*game.world, .[Text_Label, World_Matrix]);

    for view: q2 {
        labels := column(view, Text_Label);
        matrices := column(view, World_Matrix);

        for label, i: labels {
            p := matrices[i].transform.position;

            if label.screen_space {
                // It wraps as far from the right side as it is from the left.
                add_text(r, label.text, truncate(p) + r.frame_ui_origin, label.size, label.color, right = r.frame_ui_right - p.x);
            } else {
                pixel, visible := project_to_screen(vp, p, width, height);
                if visible add_text(r, label.text, pixel, label.size, label.color);
            }
        }
    }

    for game.debug.texts {
        pixel, visible := project_to_screen(vp, it.position, width, height);
        if visible add_text(r, it.text, pixel, 16, it.color);
    }

    r.stats.sprites = r.sprites.count;
    r.stats.lines = r.line_vertices.count / 2;
}

// Adds text as glyph quads, its top-left corner at `pixel`. `size` is the height in pixels; the font
// is 8 pixels high, so multiples of 8 stay crisp. Lines break at "\n". With a `right` side, they also
// wrap between words so no glyph passes it; a word wider than a whole line breaks between letters.
add_text :: (r: *Renderer, text: string, pixel: Vec2, size: float, color: Color, right := Vec2.MAX.x) {
    advance := FONT_CELL_W * size / FONT_CELL_H;
    line_height := size * 1.5;
    x := pixel.x;
    y := pixel.y;
    i := 0;

    while i < text.count {
        c := text[i];

        if c == #char "\n" {
            x = pixel.x;
            y += line_height;
            i += 1;
            continue;
        }

        if c == #char " " {
            // Spaces that a wrap would put at the start of a line are dropped.
            if x > pixel.x x += advance;
            i += 1;
            continue;
        }

        word := 0;
        while i + word < text.count && text[i + word] != #char " " && text[i + word] != #char "\n" word += 1;

        if x > pixel.x && x + word * advance > right {
            x = pixel.x;
            y += line_height;
        }

        for 0..word - 1 {
            if x > pixel.x && x + advance > right {
                x = pixel.x;
                y += line_height;
            }

            g: Gpu_Sprite;
            g.origin = .{ x, y + size, 0, 0 };
            g.axis_x = .{ advance, 0, 0, 0 };
            g.axis_y = .{ 0, -size, 0, 0 };
            g.uv = glyph_uv(text[i + it]);
            g.color = color;
            g.params = .[0, SPRITE_FONT | screen_flags(r), 0, 0];
            array_add(*r.sprites, g);

            x += advance;
        }

        i += word;
    }
}

// Where a world point lands on screen, in pixels; false behind the camera.
project_to_screen :: (vp: Mat4, p: Vec3, width: float, height: float) -> Vec2, bool {
    clip := vp * Vec4.{ p.x, p.y, p.z, 1 };
    if clip.w <= 1.0e-4 return .{}, false;

    ndc := swizzle(clip, "xy") / clip.w;
    return .{ (ndc.x * 0.5 + 0.5) * width, (0.5 - ndc.y * 0.5) * height }, true;
}

// Flags for a screen-space sprite: it is drawn straight into the output, which needs sRGB-encoded values unless its format encodes them itself.
screen_flags :: (r: *Renderer) -> u32 {
    return ifx webgpu_format_is_srgb(r.output_format) then cast(u32) SPRITE_SCREEN else cast(u32) (SPRITE_SCREEN | SPRITE_ENCODE);
}
