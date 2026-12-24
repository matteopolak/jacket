// Run by tools/bindings/recipe_tests.py for each tested version of the `ogg` recipe.

#import "Basic";
#import "Extensions/Bindings/Ogg";

// Writes packets into pages as a muxer does, and reads them back as a player does.
main :: () {
    COUNT :: 8;
    SERIAL :: 1234;

    writer: ogg_stream_state;

    assert(ogg_stream_init(*writer, SERIAL) == 0);
    defer ogg_stream_clear(*writer);

    file: [..] u8;
    defer array_free(file);

    append :: (file: *[..] u8, page: *ogg_page) {
        for 0..page.header_len - 1  array_add(file, page.header[it]);
        for 0..page.body_len - 1    array_add(file, page.body[it]);
    }

    for n: 0..COUNT - 1 {
        data: [1000] u8;

        for * data  it.* = cast,trunc(u8) (n * 31 + it_index);

        packet: ogg_packet;
        packet.packet     = data.data;
        packet.bytes      = xx (n * 100 + 1);
        packet.b_o_s      = xx ifx n == 0 then 1 else 0;
        packet.e_o_s      = xx ifx n == COUNT - 1 then 1 else 0;
        packet.granulepos = n;
        packet.packetno   = n;

        assert(ogg_stream_packetin(*writer, *packet) == 0);
    }

    page: ogg_page;

    while ogg_stream_flush(*writer, *page)  append(*file, *page);

    sync: ogg_sync_state;

    ogg_sync_init(*sync);
    defer ogg_sync_clear(*sync);

    buffer := ogg_sync_buffer(*sync, xx file.count);

    memcpy(buffer, file.data, file.count);
    assert(ogg_sync_wrote(*sync, xx file.count) == 0);

    reader: ogg_stream_state;

    assert(ogg_stream_init(*reader, SERIAL) == 0);
    defer ogg_stream_clear(*reader);

    read := 0;

    while ogg_sync_pageout(*sync, *page) == 1 {
        assert(ogg_page_serialno(*page) == SERIAL);
        assert(ogg_stream_pagein(*reader, *page) == 0);

        packet: ogg_packet;

        while ogg_stream_packetout(*reader, *packet) == 1 {
            assert(packet.bytes == read * 100 + 1);

            for 0..packet.bytes - 1  assert(packet.packet[it] == cast,trunc(u8) (read * 31 + it));

            read += 1;
        }
    }

    assert(read == COUNT);
    print("% packets in % bytes\n", read, file.count);
    print("ok\n");
}
