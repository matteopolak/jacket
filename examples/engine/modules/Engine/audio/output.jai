// Getting the mix to speakers: `Extensions/Audio_Output` moves it to a sink; on desktop the sink is a
// device installed through `audio_device_driver`.

Audio_Out :: #import "Extensions/Audio";

Audio_Output :: Audio_Out.Audio_Output;
Audio_Sink :: Audio_Out.Audio_Sink;

// `open_platform` (platform.jai) fills this in with `Extensions/Audio` for a game with a window: WebAudio in
// the browser, the system's audio natively. Another layer can install its own driver first with:
//
//     audio_device_driver = .{ open = my_open, close = my_close };
//
// where `my_open` wraps `Audio.open_device(device, rate, channels, producer)` and returns the device
// and its `*Audio_Output`, and `my_close` wraps `close_device`.
Audio_Device_Driver :: struct {
    open: (rate: s32, channels: s32, producer: Audio_Out.Audio_Producer) -> (device: *void, output: *Audio_Output);
    close: (device: *void);
}

audio_device_driver: Audio_Device_Driver;

// Plays through any sink (a test double, or a Web Audio bridge in the browser). The sink takes the
// place of the device.
attach_audio_sink :: (game: *Game, sink: Audio_Sink) {
    system := cast(*Audio_System) find_service(game, "audio");
    if !system system = enable_audio(game);

    close_output(system);

    producer := Audio_Out.Audio_Producer.{ data = system, fill = audio_fill };
    output := New(Audio_Output);
    output.* = Audio_Out.make_output(sink, producer, system.mixer.sample_rate, system.options.channels);
    system.output = output;
    system.owns_output = true;
}

#scope_module

// Opens the default output device for a game with a window, through the installed driver. With no driver
// or no device the game is silent, which is logged.
open_audio_device :: (system: *Audio_System) {
    if !audio_device_driver.open {
        log("audio: no output device driver is installed; the game is silent", level = .WARNING);
        return;
    }

    producer := Audio_Out.Audio_Producer.{ data = system, fill = audio_fill };
    device, output := audio_device_driver.open(system.mixer.sample_rate, system.options.channels, producer);

    if !device {
        log("audio: no output device; the game is silent", level = .WARNING);
        return;
    }

    system.device = device;
    system.output = output;
}

// Sends what the mixer has rendered to the output (a few chunks every frame). A device that went away
// (unplugged, or its sound server restarted) is closed and opened again once one answers: it is looked
// for after a second, then twice as long each time, up to every half minute. One that opens and plays
// nothing counts as no device, since each try can hold the game up for seconds. `now` is in seconds.
feed_output :: (system: *Audio_System, now: float64) {
    if system.output {
        Audio_Out.feed(system.output);

        if system.device && Audio_Out.has_failed(system.output) {
            log("audio: the output device went away; the game is silent until one answers", level = .WARNING);
            if Audio_Out.position(system.output) > 0 system.reopen_wait = 0;

            close_output(system);
            look_again_later(system, now);
        }
    } else if system.reopen_wait > 0 && now >= system.reopen_at {
        open_audio_device(system);
        if !system.device look_again_later(system, now);
    }
}

// Waits twice as long as the last time, from a second up to half a minute.
look_again_later :: (system: *Audio_System, now: float64) {
    system.reopen_wait = clamp(system.reopen_wait * 2, 1, 30);
    system.reopen_at = now + system.reopen_wait;
}

// Closes the output and the mixer when the game ends.
close_audio :: (system: *Audio_System) {
    close_output(system);
    free_mixer(*system.mixer);
    array_free(system.float_scratch);
    Basic.free(system);
}

close_output :: (system: *Audio_System) {
    if system.device {
        audio_device_driver.close(system.device);
        system.device = null;
        system.output = null;
    } else if system.owns_output && system.output {
        Audio_Out.close_output(system.output);
        Basic.free(system.output);
        system.output = null;
        system.owns_output = false;
    }
}

// The output's request for sound: mixes, then converts to 16-bit.
audio_fill :: (data: *void, output: [] s16) -> s64 {
    system := cast(*Audio_System) data;
    channels := system.options.channels;
    frames := output.count / channels;

    if system.float_scratch.count < output.count array_resize(*system.float_scratch, output.count, initialize = false);

    mix(*system.mixer, system.float_scratch, frames, channels);

    for 0..frames * channels - 1 {
        value := clamp(system.float_scratch[it], -1, 1) * 32767;
        output[it] = cast(s16) (value + ifx value < 0 then -0.5 else 0.5);
    }

    return frames;
}

#scope_file

Basic :: #import "Basic";
