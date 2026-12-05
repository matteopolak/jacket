// Opens the decoder's Vorbis stream if it is not open. Returns false when it cannot be opened or its
// channel count or rate differs from the decoder's.
// Sources: [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:26:15], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 0:16:25]
start_vorbis_file :: (decoder: *Cached_Ogg_Decoder) -> bool {
    if decoder.vorbis_file return true;
    if !decoder.sound_data || decoder.sound_data.buffer.count > 0x7fffffff || decoder.sound_data.buffer.count < 4 return false;

    error: s32;

    decoder.vorbis_file = V.stb_vorbis_open_memory(decoder.sound_data.buffer.data, cast(s32) decoder.sound_data.buffer.count, *error, null);
    if !decoder.vorbis_file return false;

    info := V.stb_vorbis_get_info(decoder.vorbis_file);
    if info.channels != decoder.num_channels || info.sample_rate != decoder.sampling_rate {
        V.stb_vorbis_close(decoder.vorbis_file);
        decoder.vorbis_file = null;
        return false;
    }

    return true;
}

// Creates a decoder for the Ogg Vorbis sound `data`, with pages of `_page_size_in_samples` frames, or
// returns null.
//
// Returns null when `data` is not `.OGG_COMPRESSED`, the page size is not positive or too large, or the
// stream is empty or unsupported. On success it also sets the sound's channel count, rate and length.
// The decoder points into `data`, which must outlive it.
// Sources: [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:22:58], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 0:06:23]
create_ogg_decoder :: (data: *Sound_Data, _page_size_in_samples: s64) -> *Cached_Decoder {
    push_allocator(context.default_allocator);
    if !data || data.type != .OGG_COMPRESSED || _page_size_in_samples <= 0 return null;

    frames, channels, rate := probe_compressed_format(data.buffer);
    if frames <= 0 || channels <= 0 || channels > MAX_CHANNELS_PER_SOUND || rate <= 0 return null;
    if _page_size_in_samples > 0x7fffffff / (channels * 2) return null;

    decoder := New(Cached_Ogg_Decoder);
    decoder.type = .OGG;
    decoder.sound_data = data;
    decoder.num_channels = channels;
    decoder.sampling_rate = rate;
    decoder.uncompressed_length_in_samples = frames;
    decoder.page_size_in_samples = _page_size_in_samples;
    decoder.bytes_per_mono_sample = 2;
    decoder.uncompressed_length_in_bytes = frames * channels * 2;
    decoder.make_page = make_page_ogg;
    decoder.recompute_page = refresh_vorbis_page;
    decoder.deinit_proc = free_vorbis_state;
    if !start_vorbis_file(decoder) {
        free(decoder);
        return null;
    }

    // Codec setup owns independent handles and runs outside the mixer lock.
    // Publish shared Sound_Data metadata together under the reader's lock.
    lock_player();
    data.nchannels = cast(u16) channels;
    data.sampling_rate = cast(u32) rate;
    data.nsamples_times_nchannels = frames * channels;
    assign_channel_directions(data);
    unlock_player();

    return *decoder.base;
}

// Allocates an empty page for the decoder: a buffer for one page of 16-bit interleaved samples. Allocates
// with the default allocator.
// Sources: [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 0:53:29]
make_page_ogg :: (decoder: *Cached_Decoder) -> *Cached_Decoder_Page {
    push_allocator(context.default_allocator);
    page := New(Cached_Decoder_Page);
    page.type = .OGG;
    page.owner = decoder;
    page.buffer_length_in_bytes = decoder.page_size_in_samples * decoder.num_channels * 2;
    page.data = alloc(page.buffer_length_in_bytes);
    assert(page.data != null);

    return page;
}
