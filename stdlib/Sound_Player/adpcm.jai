// How many ADPCM blocks one decoded page covers.
// Sources: [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 2:00:15]
ADPCM_BLOCKS_PER_PAGE :: 3;

// Creates a decoder that expands `data`'s IMA ADPCM blocks into 16-bit PCM pages, or returns null.
//
// Returns null when `data` is null, is not `.ADPCM_COMPRESSED`, or fails the block checks (channel count,
// block size, step indexes, payload length). A page covers `ADPCM_BLOCKS_PER_PAGE` blocks. The decoder
// points into `data`, which must outlive it; the caller frees it with [deinit].
// Sources: [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:21:42], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 2:00:18]
create_adpcm_decoder :: (data: *Sound_Data) -> *Adpcm_Decoder {
    push_allocator(context.default_allocator);
    if !valid_adpcm(data) return null;

    decoder := New(Adpcm_Decoder);
    decoder.type = .ADPCM;
    decoder.sound_data = data;
    decoder.num_channels = data.nchannels;
    decoder.sampling_rate = data.sampling_rate;
    decoder.uncompressed_length_in_samples = data.nsamples_times_nchannels / data.nchannels;
    decoder.page_size_in_samples = data.wSamplesPerBlock * ADPCM_BLOCKS_PER_PAGE;
    decoder.make_page = make_page_adpcm;
    decoder.recompute_page = refresh_adpcm_page;

    return decoder;
}

// Allocates an empty page for the decoder: a buffer for one page of 16-bit interleaved samples.
//
// The page's contents are filled in later by [refresh_adpcm_page]. Allocates with the default allocator.
// Sources: [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 3:26:26]
make_page_adpcm :: (decoder: *Cached_Decoder) -> *Cached_Decoder_Page {
    push_allocator(context.default_allocator);
    page := New(Cached_Decoder_Page);
    page.owner = decoder;
    page.type = .ADPCM;
    page.buffer_length_in_bytes = decoder.page_size_in_samples * decoder.num_channels * 2;
    page.data = alloc(page.buffer_length_in_bytes);
    assert(page.data != null);

    return page;
}

#scope_module
valid_adpcm :: (data: *Sound_Data) -> bool {
    if !data || data.type != .ADPCM_COMPRESSED || data.nchannels == 0 || data.nchannels > MAX_CHANNELS_PER_SOUND return false;

    channels := cast(s64) data.nchannels;
    if data.nBlockAlign < channels * 4 || data.wSamplesPerBlock <= 0 || data.sampling_rate == 0 return false;

    payload := data.nBlockAlign - channels * 4;
    if payload % (channels * 4) != 0 || data.wSamplesPerBlock != 1 + payload * 2 / channels return false;

    input := adpcm_payload(data);
    if input.count == 0 || input.count % data.nBlockAlign != 0 return false;
    if data.nsamples_times_nchannels < 0 || data.nsamples_times_nchannels / channels > input.count / data.nBlockAlign * data.wSamplesPerBlock return false;

    for block: 0..input.count / data.nBlockAlign - 1 {
        for channel: 0..channels - 1 {
            if input[block * data.nBlockAlign + channel * 4 + 2] > 88 return false;
        }
    }

    return true;
}

adpcm_payload :: (data: *Sound_Data) -> string {
    if data.buffer.count >= 4 && get_magic4(data.buffer, 0) == 0x46464952 {
        _, samples, success := Wav.get_wav_header(data.buffer);
        if success return samples;
        return .{};
    }

    return data.buffer;
}
