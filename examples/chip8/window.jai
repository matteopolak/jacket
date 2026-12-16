#import "Math"; // the `Vector4` that Simp draws with
#import "Extensions/Color";
#import "Input";
#import "Window_Creation";
#import "Simp";
Desktop :: #import "Extensions/Desktop";
SP :: #import "Sound_Player";

key_down :: (key: u32) -> bool {
    return (input_button_states[key] & .DOWN) != 0;
}

key_pressed :: (key: u32) -> bool {
    return (input_button_states[key] & .START) != 0;
}

// Simp takes a colour as a `Vector4` of encoded channels from 0 to 1, which it writes as they are.
simp_color :: (c: Srgba8) -> Vector4 {
    v := to_encoded_floats(c);

    return .{ v.x, v.y, v.z, v.w };
}

run_window :: (m: *Machine, rom: string, cli: Cli) -> s32 {
    fg_color, fg_ok := from_hex(cli.foreground);
    bg_color, bg_ok := from_hex(cli.background);

    if !fg_ok || !bg_ok {
        print("colours must be hex codes such as A8FF60\n", to_standard_error = true);
        return 2;
    }

    foreground := simp_color(fg_color);
    background := simp_color(bg_color);

    window := create_window(128 * cli.scale, 64 * cli.scale, "CHIP-8 | P pause N step R reset");

    if !window {
        print("no display/window\n", to_standard_error = true);
        return 1;
    }

    prepare_window(window, 0);
    set_render_target(window, .LEFT_HANDED);
    Desktop.watch_pixel_scale(window);
    samples: [4410] s16;
    for *samples it.* = ifx it_index % 100 < 50 then cast(s16) 3500 else -3500;

    sound := SP.Sound_Data.{ loaded = true, type = .LINEAR_SAMPLE_ARRAY, nchannels = 1, samples = samples.data, nsamples_times_nchannels = samples.count };
    config: SP.Sound_Player_Config;
    config.update_from_a_thread = false;
    audio := !cli.no_audio && SP.sound_player_init(config);

    defer {
        if audio SP.sound_player_shutdown();
    }

    if !cli.no_audio && !audio print("audio unavailable; continuing silently\n", to_standard_error = true);

    stream: *SP.Sound_Stream;

    if audio {
        stream = SP.make_stream(*sound);
        if stream {
            SP.set_repeating(stream, true);
            SP.start_playing(stream);
        }
    }

    keys :: "X123QWEASDZC4RFV";
    paused := false;
    frames := 0;
    accumulator: float64;
    last := seconds_since_init();

    while true {
        now := seconds_since_init();
        elapsed := min(now - last, 0.25);

        last = now;
        Desktop.update_events();
        for events_this_frame if it.type == .QUIT return 0;
        if key_pressed(cast(u32) Key_Code.ESCAPE) return 0;
        for keys set_key(m, it_index, key_down(it));
        if key_pressed(#char "P") paused = !paused;

        if key_pressed(#char "R") {
            reset(m, rom, m.quirks, cli.seed);
            accumulator = 0;
        }

        if paused {
            accumulator = 0;

            if key_pressed(#char "N") {
                m.draw_blocked = false;
                step(m, 1);
            }
        } else {
            advance_time(m, cast(u64) (elapsed * 1000000000));
            accumulator += elapsed;
            while accumulator >= 1.0 / 60.0 {
                step(m, cli.cycles_per_frame);
                accumulator -= 1.0 / 60.0;
            }
        }

        if stream stream.user_volume_scale = ifx !paused && m.sound > 0 then 1.0 else 0.0;
        if audio SP.update(cast(float) elapsed);

        // Simp re-reads the window's size and scale only when one of them changed.
        if get_window_resizes().count || Desktop.scale_events.count update_window(window);

        clear_render_target(background.x, background.y, background.z, 1);
        set_shader_for_color();
        _, _, w, h, sized := get_dimensions(window, false);
        if !sized return 1;

        scale := max(1, min(w / width(m), h / height(m)));
        ox := (w - width(m) * scale) / 2;
        oy := (h - height(m) * scale) / 2;

        for y: 0..height(m) - 1 for x : 0..width(m) - 1 {
            if m.pixels[y * 128 + x] == 0 continue;
            immediate_quad(cast(float) (ox + x * scale), cast(float) (oy + y * scale), cast(float) (ox + (x + 1) * scale), cast(float) (oy + (y + 1) * scale), foreground);
        }

        immediate_flush();
        swap_buffers(window);
        frames += 1;
        if cli.window_frames > 0 && frames >= cli.window_frames break;
        if m.halted break;

        sleep_milliseconds(1);
        reset_temporary_storage();
    }

    if m.error.count > 0 {
        print("%\n", m.error, to_standard_error = true);
        return 1;
    }

    return 0;
}
