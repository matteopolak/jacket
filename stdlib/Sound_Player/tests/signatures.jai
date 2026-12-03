// test: only(.LINUX,.MACOS)
// Compile and link evidence only.
#import "Basic";
#import "Math";
#import "Thread";
#import "Sound_Player";

Expected_18 :: #type (x: float) -> float;
probe_18: Expected_18 = perceptual_to_linear;

Expected_30 :: #type () -> s64;
probe_30: Expected_30 = count_retired_decoders;

Expected_31 :: #type (using m: *Matrix2, result: *Matrix2);
probe_31: Expected_31 = invert;

Expected_32 :: #type (stream: *Sound_Stream, index: s64);
probe_32: Expected_32 = clear_scale_accumulation;

Expected_33 :: #type (stream: *Sound_Stream) -> float;
probe_33: Expected_33 = get_target_2_closeness;

Expected_34 :: #type (dot_left: *float, dot_right: *float, closeness: float);
probe_34: Expected_34 = adjust_stereo_dots_by_closeness;

Expected_35 :: #type (stream: *Sound_Stream, plane_dir: Vector2, gain_scale: float, target: *Scale_Mapping);
probe_35: Expected_35 = accum_scale_target_2_source_mono;

Expected_36 :: #type (stream: *Sound_Stream, plane_dir: Vector2, n: s64, gain_scale: float);
probe_36: Expected_36 = accum_scale_target_2_source_n;

Expected_37 :: #type (target: *Scale_Mapping, plane_dir: Vector2, gain_scale: float);
probe_37: Expected_37 = add_vbap_gain_for_direction;

Expected_38 :: #type (index: Audio_Channel, stream: *Sound_Stream) -> bool;
probe_38: Expected_38 = skip_this_output_channel;

Expected_39 :: #type (stream: *Sound_Stream, plane_dir: Vector2, gain_scale: float, target: *Scale_Mapping);
probe_39: Expected_39 = accum_scale_target_all_source_mono;

Expected_40 :: #type (stream: *Sound_Stream, plane_dir: Vector2, n: s64, gain_scale: float);
probe_40: Expected_40 = accum_scale_target_all_source_n;

Expected_41 :: #type (stream: *Sound_Stream, position: Vector3) -> Vector2;
probe_41: Expected_41 = get_plane_dir;

Expected_42 :: #type (source_dir_index: Source_Direction) -> Audio_Channel, success: bool = true;
probe_42: Expected_42 = source_dir_to_target_dir;

Expected_43 :: #type (stream: *Sound_Stream);
probe_43: Expected_43 = update_panning;

Expected_46 :: #type () -> [] Output_Device;
probe_46: Expected_46 = get_devices;

Expected_47 :: #type (given_config: Sound_Player_Config) -> bool;
probe_47: Expected_47 = sound_player_init;

Expected_48 :: #type ();
probe_48: Expected_48 = sound_player_shutdown;

Expected_49 :: #type (stream: *Sound_Stream, num_samples: s64) -> s64;
probe_49: Expected_49 = samples_to_bytes;

Expected_50 :: #type (value: float);
probe_50: Expected_50 = set_master_volume;

Expected_51 :: #type (entity_id: s64, manager_id: s64) -> *Sound_Stream;
probe_51: Expected_51 = find;

Expected_52 :: #type (stream: *Sound_Stream);
probe_52: Expected_52 = update_desired_rate;

Expected_53 :: #type (data: *Sound_Data, category := Sound_Category.GENERAL_SFX) -> *Sound_Stream;
probe_53: Expected_53 = make_stream;

Expected_54 :: #type (stream: *Sound_Stream);
probe_54: Expected_54 = start_playing;

Expected_55 :: #type (id: s64);
probe_55: Expected_55 = stop_stream_abruptly;

Expected_56 :: #type (data: *Sound_Data);
probe_56: Expected_56 = stop_stream_abruptly;

Expected_57 :: #type (manager_id: s64);
probe_57: Expected_57 = stop_all_sounds_abruptly;

Expected_58 :: #type (stream: *Sound_Stream, position: Vector3) -> float;
probe_58: Expected_58 = get_desired_volume_perceptual;

Expected_59 :: #type (camera_position: Vector3, camera_orientation: Quaternion);
probe_59: Expected_59 = update_listener;

Expected_60 :: #type () -> s64;
probe_60: Expected_60 = get_audio_sampling_rate;

Expected_68 :: #type ();
probe_68: Expected_68 = init_sound_player_decode_queue;

Expected_69 :: #type (page: *Cached_Decoder_Page);
probe_69: Expected_69 = process_one_page;

Expected_70 :: #type (page: *Cached_Decoder_Page);
probe_70: Expected_70 = add_decode_queue_item;

Expected_71 :: #type () -> *Cached_Decoder_Page;
probe_71: Expected_71 = get_next_completed_decode_queue_item;

Expected_72 :: #type ();
probe_72: Expected_72 = pre_entity_update;

Expected_73 :: #type (dt: float);
probe_73: Expected_73 = post_entity_update;

Expected_74 :: #type (dt := FLOAT32_INFINITY);
probe_74: Expected_74 = update;

Expected_75 :: #type (stream: *Sound_Stream, repeating: bool);
probe_75: Expected_75 = set_repeating;

Expected_76 :: #type (filename: string, optional := false) -> Sound_Data;
probe_76: Expected_76 = load_audio_file;

Expected_77 :: #type (name_for_error_reporting: string, data: string) -> Sound_Data;
probe_77: Expected_77 = load_audio_data;

Expected_78 :: #type (data: string, base: s64) -> u32;
probe_78: Expected_78 = get_magic4;

Expected_90 :: #type (stream: *Sound_Stream, data: *Sound_Data, index: s64, result: *Buffer_Bounds) -> success: bool, no_overflow: bool;
probe_90: Expected_90 = get_buffer_bounds;

Expected_91 :: #type (v0: *Audio_Sample_Base, v1: *Audio_Sample_Base, nchannels: s64) -> Audio_Sample_Base;
probe_91: Expected_91 = add;

Expected_92 :: #type (v0: *Audio_Sample_Base, v1: *Audio_Sample_Base, nchannels: s64);
probe_92: Expected_92 = plus_equals;

Expected_93 :: #type (v0: *Audio_Sample_Base, v1: *Audio_Sample_Base) -> Audio_Sample_Base;
probe_93: Expected_93 = multiply;

Expected_94 :: #type (v0: *Audio_Sample_Base, k: float) -> Audio_Sample_Base;
probe_94: Expected_94 = multiply;

Expected_95 :: #type (k: float, v0: *Audio_Sample_Base) -> Audio_Sample_Base;
probe_95: Expected_95 = multiply;

Expected_96 :: #type (v0: *Audio_Sample_Base, k: float);
probe_96: Expected_96 = times_equals;

Expected_97 :: #type (source_cursor: float64) -> icursor: s64, remainder: float64;
probe_97: Expected_97 = get_icursor_and_remainder;

Expected_98 :: #type (stream: *Sound_Stream, samples: *s16, page_start: s64, page_end: s64, source_cursor: float64, samples_return: [] float, no_overflow: bool) #no_abc;
probe_98: Expected_98 = sample_n_channels;

Expected_99 :: #type (stream: *Sound_Stream, source: *Audio_Source_Sample, dest: *Audio_Dest_Sample) #no_abc;
probe_99: Expected_99 = mix_sample_into_output_streams;

Expected_100 :: #type (stream: *Sound_Stream);
probe_100: Expected_100 = maybe_wrap_play_cursor;

Expected_101 :: #type (stream: *Sound_Stream);
probe_101: Expected_101 = catch_up_volumes;

Expected_102 :: #type (accumulator: *Audio_Dest_Sample, num_samples: s64, source_cursor: float64, page: *void, page_start: s64, page_end: s64, stream: *Sound_Stream, no_overflow: bool) -> (cursor: float64, samples_written: s64);
probe_102: Expected_102 = accumulate_buffer_f;

Expected_103 :: #type (stream: *Sound_Stream, accumulator: [] Audio_Dest_Sample, num_samples: s64) -> bool;
probe_103: Expected_103 = accumulate_stream;

Expected_104 :: #type ();
probe_104: Expected_104 = advance_history_cursor;

Expected_105 :: #type (buffer: string);
probe_105: Expected_105 = fill_sample_buffer;

Expected_106 :: #type (actually_async: bool);
probe_106: Expected_106 = update_from_async_thread;

Expected_107 :: #type (thread: *Thread) -> s64;
probe_107: Expected_107 = async_audio_update;

Expected_113 :: #type (decoder: *Cached_Decoder, play_cursor: s64) -> s64;
probe_113: Expected_113 = get_base_address;

Expected_114 :: #type (using decoder: *Cached_Decoder);
probe_114: Expected_114 = unmark_all_pages;

Expected_115 :: #type (using decoder: *Cached_Decoder, start: s64, end: s64);
probe_115: Expected_115 = mark_relevant_pages;

Expected_116 :: #type (using decoder: *Cached_Decoder);
probe_116: Expected_116 = free_unmarked_pages;

Expected_117 :: #type (using decoder: *Cached_Decoder, start_address: s64) -> *Cached_Decoder_Page;
probe_117: Expected_117 = find_page_by_base_address;

Expected_118 :: #type (using decoder: *Cached_Decoder, play_cursor: s64) -> (found: bool, start_address: s64, end_address: s64, data: *void);
probe_118: Expected_118 = find_page_containing_cursor;

Expected_119 :: #type (using decoder: *Cached_Decoder);
probe_119: Expected_119 = deinit;

Expected_120 :: #type (data: *Sound_Data, _page_size_in_samples: s64) -> *Cached_Decoder;
probe_120: Expected_120 = create_ogg_decoder;

Expected_121 :: #type (decoder: *Cached_Decoder);
probe_121: Expected_121 = deinit_proc_ogg;

Expected_122 :: #type (using decoder: *Cached_Decoder) -> *Cached_Decoder_Page;
probe_122: Expected_122 = make_page_ogg;

Expected_123 :: #type (using decoder: *Cached_Decoder, _page: *Cached_Decoder_Page);
probe_123: Expected_123 = recompute_page_ogg;

Expected_124 :: #type (using decoder: *Cached_Ogg_Decoder) -> bool;
probe_124: Expected_124 = start_vorbis_file;

Expected_125 :: #type (s: string) -> (num_samples: s64, num_channels: s64, sampling_rate: s64);
probe_125: Expected_125 = get_compressed_rate_channels_and_size;

Expected_128 :: #type (data: *Sound_Data) -> *Adpcm_Decoder;
probe_128: Expected_128 = create_adpcm_decoder;

Expected_129 :: #type (using decoder: *Cached_Decoder) -> *Cached_Decoder_Page;
probe_129: Expected_129 = make_page_adpcm;

Expected_130 :: #type (using decoder: *Cached_Decoder, page: *Cached_Decoder_Page);
probe_130: Expected_130 = recompute_page_adpcm;

#if OS == .WINDOWS {
    Expected_133 :: #type (speaker_config: s32) -> DSSPEAKER;
    probe_133: Expected_133 = CONFIG;
}

#if OS == .WINDOWS {
    Expected_152 :: #type (speaker_config: s32) -> u8;
    probe_152: Expected_152 = GEOMETRY;
}

#if OS == .WINDOWS {
    Expected_189 :: #type () -> (currently_buffered: s64, minimum_prebuffered: s64);
    probe_189: Expected_189 = backend_count_buffered_bytes;
}

#if OS == .LINUX {
    Expected_190 :: #type () -> (buffered_bytes: s64, minimum_prebuffered_bytes: s64);
    probe_190: Expected_190 = backend_count_buffered_bytes;
}

#if OS == .MACOS {
    Expected_191 :: #type () -> (currently_buffered: s64, minimum_prebuffered_bytes: s64);
    probe_191: Expected_191 = backend_count_buffered_bytes;
}

#if OS == .WINDOWS {
    Expected_192 :: #type () -> [] Output_Device;
    probe_192: Expected_192 = backend_get_devices;
}

#if OS == .LINUX {
    Expected_193 :: #type () -> [] Output_Device;
    probe_193: Expected_193 = backend_get_devices;
}

#if OS == .MACOS {
    Expected_194 :: #type () -> [] Output_Device;
    probe_194: Expected_194 = backend_get_devices;
}

#if OS == .WINDOWS {
    Expected_195 :: #type (config: Sound_Player_Config) -> Backend_Properties;
    probe_195: Expected_195 = backend_init;
}

#if OS == .LINUX {
    Expected_196 :: #type (config: Sound_Player_Config) -> Backend_Properties;
    probe_196: Expected_196 = backend_init;
}

#if OS == .MACOS {
    Expected_197 :: #type (config: Sound_Player_Config) -> Backend_Properties;
    probe_197: Expected_197 = backend_init;
}

#if OS == .WINDOWS {
    Expected_198 :: #type (bytes_to_lock: s64) -> Fill_Region_Result, bool;
    probe_198: Expected_198 = backend_lock_fill_regions;
}

#if OS == .LINUX {
    Expected_199 :: #type (bytes_to_lock: s64) -> Fill_Region_Result, bool;
    probe_199: Expected_199 = backend_lock_fill_regions;
}

#if OS == .MACOS {
    Expected_200 :: #type (bytes_to_lock: s64) -> Fill_Region_Result, bool;
    probe_200: Expected_200 = backend_lock_fill_regions;
}

#if OS == .WINDOWS {
    Expected_201 :: #type () -> bool;
    probe_201: Expected_201 = backend_needs_async_update_from_main_thread;
}

#if OS == .LINUX {
    Expected_202 :: #type () -> bool;
    probe_202: Expected_202 = backend_needs_async_update_from_main_thread;
}

#if OS == .MACOS {
    Expected_203 :: #type () -> bool;
    probe_203: Expected_203 = backend_needs_async_update_from_main_thread;
}

#if OS == .WINDOWS {
    Expected_204 :: #type ();
    probe_204: Expected_204 = backend_play;
}

#if OS == .LINUX {
    Expected_205 :: #type ();
    probe_205: Expected_205 = backend_play;
}

#if OS == .MACOS {
    Expected_206 :: #type ();
    probe_206: Expected_206 = backend_play;
}

#if OS == .WINDOWS {
    Expected_207 :: #type (result: Fill_Region_Result);
    probe_207: Expected_207 = backend_release_fill_regions;
}

#if OS == .LINUX {
    Expected_208 :: #type (result: Fill_Region_Result);
    probe_208: Expected_208 = backend_release_fill_regions;
}

#if OS == .MACOS {
    Expected_209 :: #type (result: Fill_Region_Result);
    probe_209: Expected_209 = backend_release_fill_regions;
}

#if OS == .WINDOWS {
    Expected_210 :: #type ();
    probe_210: Expected_210 = backend_shutdown;
}

#if OS == .LINUX {
    Expected_211 :: #type ();
    probe_211: Expected_211 = backend_shutdown;
}

#if OS == .MACOS {
    Expected_212 :: #type ();
    probe_212: Expected_212 = backend_shutdown;
}

#if OS == .WINDOWS {
    Expected_215 :: #type (dest: *GUID);
    probe_215: Expected_215 = init_KSDATAFORMAT_SUBTYPE_PCM;
}

#if OS == .WINDOWS {
    Expected_216 :: #type (using w: *Waveformatex, nchannels: s16);
    probe_216: Expected_216 = init_wave_format;
}

main :: () {
    assert(probe_18 != null);
    assert(probe_30 != null);
    assert(probe_31 != null);
    assert(probe_32 != null);
    assert(probe_33 != null);
    assert(probe_34 != null);
    assert(probe_35 != null);
    assert(probe_36 != null);
    assert(probe_37 != null);
    assert(probe_38 != null);
    assert(probe_39 != null);
    assert(probe_40 != null);
    assert(probe_41 != null);
    assert(probe_42 != null);
    assert(probe_43 != null);
    assert(probe_46 != null);
    assert(probe_47 != null);
    assert(probe_48 != null);
    assert(probe_49 != null);
    assert(probe_50 != null);
    assert(probe_51 != null);
    assert(probe_52 != null);
    assert(probe_53 != null);
    assert(probe_54 != null);
    assert(probe_55 != null);
    assert(probe_56 != null);
    assert(probe_57 != null);
    assert(probe_58 != null);
    assert(probe_59 != null);
    assert(probe_60 != null);
    assert(probe_68 != null);
    assert(probe_69 != null);
    assert(probe_70 != null);
    assert(probe_71 != null);
    assert(probe_72 != null);
    assert(probe_73 != null);
    assert(probe_74 != null);
    assert(probe_75 != null);
    assert(probe_76 != null);
    assert(probe_77 != null);
    assert(probe_78 != null);
    assert(probe_90 != null);
    assert(probe_91 != null);
    assert(probe_92 != null);
    assert(probe_93 != null);
    assert(probe_94 != null);
    assert(probe_95 != null);
    assert(probe_96 != null);
    assert(probe_97 != null);
    assert(probe_98 != null);
    assert(probe_99 != null);
    assert(probe_100 != null);
    assert(probe_101 != null);
    assert(probe_102 != null);
    assert(probe_103 != null);
    assert(probe_104 != null);
    assert(probe_105 != null);
    assert(probe_106 != null);
    assert(probe_107 != null);
    assert(probe_113 != null);
    assert(probe_114 != null);
    assert(probe_115 != null);
    assert(probe_116 != null);
    assert(probe_117 != null);
    assert(probe_118 != null);
    assert(probe_119 != null);
    assert(probe_120 != null);
    assert(probe_121 != null);
    assert(probe_122 != null);
    assert(probe_123 != null);
    assert(probe_124 != null);
    assert(probe_125 != null);
    assert(probe_128 != null);
    assert(probe_129 != null);
    assert(probe_130 != null);
    #if OS == .WINDOWS assert(probe_133 != null);
    #if OS == .WINDOWS assert(probe_152 != null);
    #if OS == .WINDOWS assert(probe_189 != null);
    #if OS == .LINUX assert(probe_190 != null);
    #if OS == .MACOS assert(probe_191 != null);
    #if OS == .WINDOWS assert(probe_192 != null);
    #if OS == .LINUX assert(probe_193 != null);
    #if OS == .MACOS assert(probe_194 != null);
    #if OS == .WINDOWS assert(probe_195 != null);
    #if OS == .LINUX assert(probe_196 != null);
    #if OS == .MACOS assert(probe_197 != null);
    #if OS == .WINDOWS assert(probe_198 != null);
    #if OS == .LINUX assert(probe_199 != null);
    #if OS == .MACOS assert(probe_200 != null);
    #if OS == .WINDOWS assert(probe_201 != null);
    #if OS == .LINUX assert(probe_202 != null);
    #if OS == .MACOS assert(probe_203 != null);
    #if OS == .WINDOWS assert(probe_204 != null);
    #if OS == .LINUX assert(probe_205 != null);
    #if OS == .MACOS assert(probe_206 != null);
    #if OS == .WINDOWS assert(probe_207 != null);
    #if OS == .LINUX assert(probe_208 != null);
    #if OS == .MACOS assert(probe_209 != null);
    #if OS == .WINDOWS assert(probe_210 != null);
    #if OS == .LINUX assert(probe_211 != null);
    #if OS == .MACOS assert(probe_212 != null);
    #if OS == .WINDOWS assert(probe_215 != null);
    #if OS == .WINDOWS assert(probe_216 != null);
    print("ok\n");
}

#scope_file
#if OS == .WINDOWS {
    W :: #import "Windows";
    Wave :: #import "Wav_File";

    GUID :: W.GUID;
    Waveformatex :: Wave.Waveformatex;
}
