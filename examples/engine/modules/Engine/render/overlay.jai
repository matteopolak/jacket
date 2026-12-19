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

    // Text in the world is drawn with the scene, after the sprites.
    world_sprites_text: [..] Gpu_Sprite;
    world_sprites_text.allocator = frame_allocator(r.frame_memory);
    screen_text_start := r.sprites.count;

    gather_text(r, game, *world_sprites_text);

    // `gather_text` put screen text in `r.sprites`; the world text goes before it.
    screen_text: [] Gpu_Sprite = .{ r.sprites.count - screen_text_start, r.sprites.data + screen_text_start };
    screen_copy := array_copy(screen_text,, frame_allocator(r.frame_memory));

    r.sprites.count = screen_text_start;
    for world_sprites_text array_add(*r.sprites, it);

    r.world_sprite_count = cast(s32) r.sprites.count;
    for screen_sprites array_add(*r.sprites, it.sprite);
    for screen_copy array_add(*r.sprites, it);

    // Debug text: the pixel font, at its projected position.
    vp := r.frame_view_proj;
    width := r.frame.screen.x;
    height := r.frame.screen.y;

    for game.debug.texts {
        pixel, visible := project_to_screen(vp, it.position, width, height);
        if visible add_text(r, it.text, pixel, 16, it.color);
    }

    r.stats.sprites = r.sprites.count;
    r.stats.lines = r.line_vertices.count / 2;
}

// Lays out every `Text` and adds its glyphs: text in the world goes to `world` (drawn with the scene),
// screen text to `r.sprites`. Then uploads the SDF atlas if the glyphs changed it.
gather_text :: (r: *Renderer, game: *Game, world: *[..] Gpu_Sprite) {
    fonts := *game.fonts;

    // An atlas that filled up last frame starts over; this frame's layouts fill it again.
    Font_Module.reset_atlas_if_full(*fonts.text);

    vp := r.frame_view_proj;
    width := r.frame.screen.x;
    height := r.frame.screen.y;
    camera_right := r.frame_camera_rotation * Vec3.{ 1, 0, 0 };
    camera_up := r.frame_camera_rotation * Vec3.{ 0, 1, 0 };

    layout: Text_Layout;
    layout.quads.allocator = frame_allocator(r.frame_memory);

    q := query(*game.world, .[Text, World_Matrix]);

    for view: q {
        texts := column(view, Text);
        matrices := column(view, World_Matrix);

        for text, i: texts {
            if !text.text.count continue;

            t := matrices[i].transform;

            if text.in_world && !text.screen_space {
                layout_text(fonts, text, .{}, *layout);

                right := ifx text.billboard then camera_right else t.rotation * Vec3.{ 1, 0, 0 };
                up := ifx text.billboard then camera_up else t.rotation * Vec3.{ 0, 1, 0 };

                right *= t.scale.x;
                up *= t.scale.y;

                for layout.quads {
                    // The quad's first corner is its bottom left; layout y runs down, the world's up.
                    corner := t.position + right * it.x - up * (it.y + it.h);
                    array_add(world, glyph_sprite(it, corner, right * it.w, up * it.h, 0));
                }

                continue;
            }

            anchor: Vec2;
            wrap: Text_Wrap;

            if text.screen_space {
                anchor = truncate(t.position) + r.frame_ui_origin;
                // Without a box it wraps before the edge it grows toward, as far from that edge as its
                // anchor is from the other one.
                gap_left := anchor.x - r.frame_ui_origin.x;
                gap_right := r.frame_ui_right - anchor.x;

                wrap = .{ right = max(gap_right - gap_left, 0), left = max(gap_left - gap_right, 0) };
            } else {
                visible: bool;
                anchor, visible = project_to_screen(vp, t.position, width, height);
                if !visible continue;
            }

            layout_text(fonts, text, wrap, *layout);

            for layout.quads {
                corner := Vec3.{ anchor.x + it.x, anchor.y + it.y + it.h, 0 };
                array_add(*r.sprites, glyph_sprite(it, corner, .{ it.w, 0, 0 }, .{ 0, -it.h, 0 }, screen_flags(r)));
            }
        }
    }

    upload_sdf_atlas(r, fonts);
}

// A glyph quad as a sprite: `corner` is its bottom-left, the axes its width and height.
glyph_sprite :: (quad: Text_Quad, corner: Vec3, axis_x: Vec3, axis_y: Vec3, flags: u32) -> Gpu_Sprite {
    g: Gpu_Sprite;
    edge := quad.edge;

    g.origin = .{ corner.x, corner.y, corner.z, 0 };
    g.axis_x = .{ axis_x.x, axis_x.y, axis_x.z, 0 };
    g.axis_y = .{ axis_y.x, axis_y.y, axis_y.z, 0 };
    g.uv = .{ quad.uv.x, quad.uv.y, quad.uv.z - quad.uv.x, quad.uv.w - quad.uv.y };
    g.color = quad.color;
    g.params = .[0, SPRITE_SDF | flags, (cast(*u32) *edge).*, 0];

    return g;
}

// Copies the SDF atlas to its texture when glyphs were added since the last copy.
upload_sdf_atlas :: (r: *Renderer, fonts: *Game_Fonts) {
    pixels, width, height, version := Font_Module.sdf_atlas_image(*fonts.text);

    if version == r.sdf_version || !pixels.count return;

    write_texture(*r.gpu, *r.sdf, pixels.data, cast(s32) width, cast(s32) height, 1);
    r.sdf_version = version;
    r.stats.sdf_uploads += 1;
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
