// Types shared by the player, the mixer and the decoders.

// Output speakers, in the order of the mixer's output frame.
// Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 2:14:18], [@jblow-stream-2021-03-24-making-gains, 3:44:10], [@jblow-stream-2019-01-29-compiler-programming-7, 0:26:34]
Audio_Channel :: enum u16 {
    FRONT_LEFT :: 0;
    FRONT_RIGHT :: 1;
    CENTER :: 2;
    SUBWOOFER :: 3;
    REAR_LEFT :: 4;
    REAR_RIGHT :: 5;
    EXTEND_LEFT :: 6;
    EXTEND_RIGHT :: 7;
}

// The number of `Audio_Channel` values.
ACHANNEL_MAX :: #run enum_highest_value(Audio_Channel) + 1;
// The most channels the output can have: `ACHANNEL_MAX`.
// Sources: [@jblow-stream-2021-03-24-making-gains, 3:44:16], [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 0:56:45], [@jblow-stream-2019-01-29-programming-slideshow-software-from-scratch-0qdfsluqkv0, 0:35:51]
OUTPUT_CHANNELS_MAX :: ACHANNEL_MAX;

// The most channels one sound can have.
// Sources: [@jblow-stream-2021-03-24-making-gains, 3:44:10], [@jblow-stream-2019-01-29-compiler-programming-7, 0:26:34], [@jblow-stream-2019-01-29-programming-slideshow-software-from-scratch-0qdfsluqkv0, 0:35:51]
MAX_CHANNELS_PER_SOUND :: 8;

// Groups of streams that share a mix level.
// Sources: [@qiekn/enigmash, src/core/audio.jai:2], [@jdiaz97/bombjai, src/core/assets.jai:136], [@mohankumargupta/shortcuts, shortcuts.jai:187]
Sound_Category :: enum u32 {
    GENERAL_SFX :: 0;
    AMBIENCES :: 1;
    FOOTSTEPS :: 2;
    UI :: 3;
    MUSIC :: 4;
}

// Where one channel of a sound sits relative to the listener.
// Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 2:15:05], [@jblow-stream-2021-03-24-making-gains, 3:45:14], [@jblow-stream-2019-01-29-compiler-programming-7, 0:26:34]
Source_Direction :: enum u16 {
    MONO :: 0;
    LEFT :: 1;
    RIGHT :: 2;
    FRONT_LEFT :: 3;
    FRONT_RIGHT :: 4;
    REAR_LEFT :: 5;
    REAR_RIGHT :: 6;
    CENTER_FORWARD :: 7;
    SUBWOOFER_CENTER_FORWARD :: 8;
    EXTEND_LEFT :: 9;
    EXTEND_RIGHT :: 10;
}

// The number of `Source_Direction` values.
// Sources: [@jblow-stream-2021-03-29-compiler-thread-stuff, 2:14:38], [@jblow-stream-2019-09-04-compiler-stuff, 2:00:09]
NUM_SOURCE_DIRECTIONS :: #run enum_highest_value(Source_Direction) + 1;

// Gain of each output channel for one input channel: the target, the value reached so far while
// ramping, and the per-sample step.
// Sources: [@jblow-stream-2025-07-30-temporary-ai-voice-acting-short-stream, 0:50:24], [@jblow-stream-2021-03-29-compiler-thread-stuff, 2:15:14], [@jblow-stream-2019-09-04-compiler-stuff, 2:00:09]
Scale_Mapping :: struct {
    source_scale_for_this_output_index: [OUTPUT_CHANNELS_MAX] float;
    interpolated_source_scale_for_this_output_index: [OUTPUT_CHANNELS_MAX] float;
    dvolume_dsample: [OUTPUT_CHANNELS_MAX] float;
}

// One frame of float samples, one per channel.
Audio_Sample_Base :: struct {
    channels: [MAX_CHANNELS_PER_SOUND] float;
}

// One frame of audio read from a source: a sample for each channel.
// Sources: [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:26:30]
Audio_Source_Sample :: struct {
    using base: Audio_Sample_Base;
}

// One frame of audio being mixed for the output: a sample for each channel.
// Sources: [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:26:30]
Audio_Dest_Sample :: struct {
    using base: Audio_Sample_Base;
}

// A loaded sound: raw 16-bit samples, or compressed data that is decoded while it plays.
// Sources: [@qiekn/enigmash, src/core/audio.jai:1], [@jdiaz97/bombjai, game.jai:30], [@mohankumargupta/shortcuts, shortcuts.jai:103]
Sound_Data :: struct {
    using resource: struct {
        name: string;
        full_path: string;
        loaded := false;
        skip_load := false;
    };

    Kind :: enum {
        UNINITIALIZED;
        LINEAR_SAMPLE_ARRAY;
        OGG_COMPRESSED;
        ADPCM_COMPRESSED;
    }

    type := Kind.UNINITIALIZED;

    // Interleaved 16-bit samples in `samples`: frames times channels.
    nsamples_times_nchannels: s64;

    nchannels: u16 = 1;
    sampling_rate: u32 = 44100;

    // The bytes the sound was loaded from. `samples` points into it for uncompressed audio.
    buffer: string;
    samples: *s16;

    volume_scale: float = 1;
    silence_before_repeat: float = 0;

    filename_to_stream_from: string;
    source_directions: [MAX_CHANNELS_PER_SOUND] Source_Direction;

    // ADPCM block size in bytes and samples per block.
    nBlockAlign: s32 = 0;
    wSamplesPerBlock: s32 = 0;
}

// A sound being played. Set the public fields before `start_playing`.
// Sources: [@jblow-stream-2025-07-30-temporary-ai-voice-acting-short-stream, 0:50:24], [@tackwin/iceescape, src/win32_wgpu_platform.jai:295], [@qiekn/enigmash, src/core/audio.jai:25]
Sound_Stream :: struct {
    user_data_u64: u64;
    user_data_pointer: *void;

    manager_id: s64;
    entity_id: s64;

    sound_name: string;

    user_flags: enum u32 {
        REPEATING :: 0x1;
        SPATIALIZED :: 0x2;
        MUSIC :: 0x10;
        VOICEOVER :: 0x20;
        IS_FOOTSTEP :: 0x40;
        DO_NOT_KILL :: 0x80;
        PAUSED_DUE_TO_MENU :: 0x100;
        WAS_PAUSED_DUE_TO_MENU :: 0x200;
        AMBIENT :: 0x400;
    }

    internal_flags: enum u32 {
        FIRST_VOLUME_UPDATE :: 0x2;
        WAITING_FOR_INITIAL_DECODER_PAGES :: 0x4;
        FADING_OUT :: 0x8;
    }

    num_channels: s32 = 2;
    sound_data: *Sound_Data;
    decoder: *Cached_Decoder;

    category: Sound_Category;

    // Frames; the repeat range is [start, end), and -1 as the end means the whole sound.
    repeat_start_position: s64;
    repeat_end_position: s64 = -1;

    universe_volume_scale := 1.0;
    user_volume_scale := 1.0;

    // Position of the read cursor in frames, with the fraction between two frames.
    play_cursor: float64 = 0;
    silent_samples_at_start_of_play: s64 = 0;

    marked := false;
    inaudible := false;

    position: Vector3;
    orientation: Quaternion;
    inner_radius := 0.5;
    outer_radius := 10.0;

    rate_scale := 1.0;

    samples_streamed_since_entity_update: s64;

    max_gain: float;
    last_plane_dir: Vector2;
    debug_display_volume: float = 0;

    silent_this_frame := false;
    debug_watch := false;

    current_rate: float = 1;
    desired_rate: float = 1;

    input_scale_mappings: [MAX_CHANNELS_PER_SOUND] Scale_Mapping;

    initial_samples_fetched: s64;
    samples_needed_to_start_playing: s64;
}

// What a backend reports about the output it opened.
Backend_Properties :: struct {
    initted := false;

    num_channels: s32;
    channel_names: [] string;

    output_sampling_rate: s32;
}

// An audio output the system offers: its `name`, the `hints` the backend gives for it and its
// `device_index`.
Output_Device :: struct {
    name: string;
    hints: [] string;
    device_index: s64;
}

// The settings of the sound player.
// Sources: [@jai-toolbox/engine, windowed_program.jai:96]
Sound_Player_Config :: struct {
    // Mix on a thread of the player's own instead of from `update`.
    update_from_a_thread := true;
    audible_when_window_is_not_in_focus := false;
    // Streams stay alive across `update` unless the caller unmarks them.
    keep_sounds_alive_by_default := true;

    seconds_to_fill_ahead := 2.4 / 60.0;

    set_async_thread_priority: () -> ();

    // Called once for every stream that is freed.
    release_asset: (stream: *Sound_Stream, data: *Sound_Data);
}

// The writable parts of the output queue. A backend with one contiguous region leaves `buffer1` empty.
// Sources: [@jblow-stream-2019-01-29-compiler-programming-7, 2:07:18]
Fill_Region_Result :: struct {
    buffer0: string;
    buffer1: string;
}

// A span of frames of a sound that can be read from `memory`.
// Sources: [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 1:47:41], [@jblow-2018-07-26-game-engine-programming-sound-hud, 1:40:32], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 3:36:26]
Buffer_Bounds :: struct {
    start, end: s64;
    memory: *void;
}

// A speaker pair that a sound can be panned between, with the inverse of the matrix of their directions.
// Sources: [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 0:54:45], [@jblow-2018-07-26-game-engine-programming-sound-hud, 1:39:54]
Vbap_Arc :: struct {
    speaker1: Audio_Channel;
    speaker2: Audio_Channel;

    l_inverse: Matrix2;
}

// How a cached sound is compressed: `OGG` or `ADPCM`.
// Sources: [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:26:15], [@jblow-2016-03-04-demo-code-modification, 0:55:31], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 0:16:03]
Decoder_Type :: enum {
    OGG :: 0;
    ADPCM :: 1;
}

// A run of decoded frames. Addresses are frame indexes and `end_address` is exclusive.
// Sources: [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:22:12], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 0:16:03]
Cached_Decoder_Page :: struct {
    type: Decoder_Type;
    owner: *Cached_Decoder;

    start_address: s64 = -1;
    end_address: s64 = -1;
    page_index: s64 = -1;

    data: *void;

    buffer_length_in_bytes: s64;

    num_samples_contained: s64;

    marked := false;
}

// Decodes a compressed sound page by page. The codec supplies the procedures.
// Sources: [@jblow-2016-03-04-demo-code-modification, 1:21:31], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 0:17:35]
Cached_Decoder :: struct {
    type: Decoder_Type;

    pages: [..] *Cached_Decoder_Page;
    // Start addresses of pages that were handed to the decode queue and not yet collected.
    issued_start_addresses: [..] s64;

    page_size_in_samples: s64 = -1;
    uncompressed_length_in_samples: s64 = 0;

    num_channels: s64;
    sampling_rate: s64;

    sound_data: *Sound_Data;
    stream: *Sound_Stream;

    // When true, pages are decoded on the spot instead of on the decode thread.
    do_not_queue := true;

    deinit_proc: (decoder: *Cached_Decoder) -> ();

    add_decode_queue_item: (page: *Cached_Decoder_Page) -> ();

    recompute_page: (decoder: *Cached_Decoder, page: *Cached_Decoder_Page) -> ();
    make_page: (decoder: *Cached_Decoder) -> *Cached_Decoder_Page;
}

// A cached decoder for Ogg Vorbis or Opus data. `vorbis_file` is the open stream, and `seek_base`
// and `opus_pre_skip` place frames in it.
// Sources: [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:26:25]
Cached_Ogg_Decoder :: struct {
    using base: Cached_Decoder;

    vorbis_file: *V.stb_vorbis;

    seek_base: s64;
    opus_pre_skip: s64;

    bytes_per_mono_sample: s64;
    uncompressed_length_in_bytes: s64;

    bitrate_low: s64;
    bitrate_nominal: s64;
    bitrate_high: s64;
}

// A cached decoder for IMA ADPCM data.
// Sources: [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 1:30:17]
Adpcm_Decoder :: struct {
    using base: Cached_Decoder;
}
