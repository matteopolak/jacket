// Headless checks of the ring buffer and the output controller against a fake sink that plays
// frames only when the test says so. The device path is not covered here.
#import "Basic";
#import "Extensions/Testing";
Out :: #import "Extensions/Audio";

// A sink that keeps what it was given, in order, and lets the test play part of it.
Fake_Sink :: struct {
    queue: [..] s16; // interleaved, not yet played
    heard: [..] s16; // interleaved, played
    channels: s64 = 1;
    paused: bool;
    clears: s64;
    pauses: s64;
    fail_puts: bool;
}

fake_put :: (data: *void, samples: [] s16) -> bool {
    sink := cast(*Fake_Sink) data;
    if sink.fail_puts return false;

    for samples array_add(*sink.queue, it);

    return true;
}

fake_queued :: (data: *void) -> s64 {
    sink := cast(*Fake_Sink) data;

    return sink.queue.count / sink.channels;
}

fake_clear :: (data: *void) {
    sink := cast(*Fake_Sink) data;

    sink.queue.count = 0;
    sink.clears += 1;
}

fake_pause :: (data: *void, paused: bool) {
    sink := cast(*Fake_Sink) data;

    sink.paused = paused;
    sink.pauses += 1;
}

// What the device does: play `frames` from the queue unless paused.
play :: (sink: *Fake_Sink, frames: s64) {
    if sink.paused return;

    count := min(frames * sink.channels, cast(s64) sink.queue.count);

    for 0..count - 1 array_add(*sink.heard, sink.queue[it]);

    remaining := sink.queue.count - count;

    for 0..remaining - 1 sink.queue[it] = sink.queue[count + it];

    sink.queue.count = remaining;
}

as_sink :: (sink: *Fake_Sink) -> Out.Audio_Sink {
    return .{ sink, fake_put, fake_queued, fake_clear, fake_pause, null };
}

// A producer of a counting ramp: frame n holds the sample n on every channel. It hands out at
// most `limit` frames per call so chunk sizes differ from the controller's.
Ramp :: struct {
    next: s64;
    end: s64 = 1000000;
    channels: s64 = 1;
    limit: s64 = 7;
    seeks: s64;
    refuse_seek: bool;
}

ramp_fill :: (data: *void, output: [] s16) -> s64 {
    ramp := cast(*Ramp) data;
    frames := min(min(output.count / ramp.channels, ramp.limit), ramp.end - ramp.next);

    if frames <= 0 return 0;

    for f: 0..frames - 1 for c : 0..ramp.channels - 1 output[f * ramp.channels + c] = cast,trunc(s16) (ramp.next + f);

    ramp.next += frames;

    return frames;
}

ramp_seek :: (data: *void, frame: s64) -> bool {
    ramp := cast(*Ramp) data;

    ramp.seeks += 1;
    if ramp.refuse_seek return false;

    ramp.next = min(frame, ramp.end);

    return true;
}

as_producer :: (ramp: *Ramp) -> Out.Audio_Producer {
    return .{ ramp, ramp_fill, ramp_seek };
}

// Updates until the output stops changing what the sink holds.
settle :: (output: *Out.Audio_Output) {
    for 0..50 Out.feed(output);
}

ring_wraps_and_counts_whole_frames :: () {
    ring := Out.make_ring(4, 2);

    defer Out.free_ring(*ring);
    expect_equal(Out.ring_writable(*ring), 4);
    expect_equal(Out.ring_readable(*ring), 0);

    a := s16.[1, 2, 3, 4, 5, 6]; // three stereo frames

    expect_equal(Out.ring_write(*ring, a), 3);
    expect_equal(Out.ring_writable(*ring), 1);

    // A write that does not fit takes the frames that do, never half a frame.
    b := s16.[7, 8, 9, 10];

    expect_equal(Out.ring_write(*ring, b), 1);
    expect_equal(Out.ring_readable(*ring), 4);

    out: [4] s16;

    expect_equal(Out.ring_read(*ring, out), 2);
    expect_equal(out[0], 1);
    expect_equal(out[3], 4);

    // Wrap: two more frames fit behind the read position.
    c := s16.[11, 12, 13, 14];

    expect_equal(Out.ring_write(*ring, c), 2);

    all: [8] s16;

    expect_equal(Out.ring_read(*ring, all), 4);
    expected := s16.[5, 6, 7, 8, 11, 12, 13, 14];
    for expected expect_equal(all[it_index], it);

    expect_equal(Out.ring_read(*ring, all), 0);
    Out.ring_write(*ring, a);
    Out.ring_clear(*ring);
    expect_equal(Out.ring_readable(*ring), 0);
    expect_equal(Out.ring_writable(*ring), 4);
} @test

ring_ignores_a_trailing_partial_frame :: () {
    ring := Out.make_ring(8, 2);

    defer Out.free_ring(*ring);

    odd := s16.[1, 2, 3];

    expect_equal(Out.ring_write(*ring, odd), 1);

    out: [3] s16;

    expect_equal(Out.ring_read(*ring, out), 1);
} @test

frames_reach_the_sink_in_order_without_gaps :: () {
    sink: Fake_Sink;
    ramp: Ramp;
    output := Out.make_output(as_sink(*sink), as_producer(*ramp), 48000, 1);

    defer Out.close_output(*output);

    for 0..200 {
        Out.feed(*output);
        play(*sink, 100);
    }

    require(sink.heard.count > 1000);
    for sink.heard expect_equal(it, cast,trunc(s16) it_index);

    // The sink is never filled past its target, so a pause or seek has little to throw away.
    expect(Out.queued_limit(*output) > 0);
    expect(sink.queue.count <= Out.queued_limit(*output));
    array_free(sink.queue);
    array_free(sink.heard);
} @test

position_counts_frames_played_not_frames_queued :: () {
    sink: Fake_Sink;
    ramp: Ramp;
    output := Out.make_output(as_sink(*sink), as_producer(*ramp), 48000, 1);

    defer Out.close_output(*output);
    defer array_free(sink.queue);
    defer array_free(sink.heard);

    Out.feed(*output);
    expect_equal(Out.position(*output), 0);
    play(*sink, 100);
    expect_equal(Out.position(*output), 100);
    play(*sink, 25);
    expect_equal(Out.position(*output), 125);
} @test

pause_stops_the_sink_at_once_and_resume_continues_exactly :: () {
    sink: Fake_Sink;
    ramp: Ramp;
    output := Out.make_output(as_sink(*sink), as_producer(*ramp), 48000, 1);

    defer Out.close_output(*output);
    defer array_free(sink.queue);
    defer array_free(sink.heard);

    settle(*output);
    play(*sink, 50);
    Out.pause(*output);

    // The sink was told before pause returned: nothing queued can be heard from now on.
    expect(sink.paused);
    expect(Out.is_paused(*output));

    heard := sink.heard.count;
    queued := sink.queue.count;

    play(*sink, 1000);
    expect_equal(sink.heard.count, heard);

    // While paused, feeding gives the sink nothing.
    for 0..20 Out.feed(*output);

    expect_equal(sink.queue.count, queued);
    expect_equal(Out.position(*output), 50);

    Out.resume(*output);
    expect(!sink.paused);
    settle(*output);
    play(*sink, 300);

    for sink.heard expect_equal(it, cast,trunc(s16) it_index);

    expect(sink.heard.count > heard);
} @test

seek_drops_what_was_buffered_and_the_next_frame_is_the_target :: () {
    sink: Fake_Sink;
    ramp: Ramp;
    output := Out.make_output(as_sink(*sink), as_producer(*ramp), 48000, 1);

    defer Out.close_output(*output);
    defer array_free(sink.queue);
    defer array_free(sink.heard);

    settle(*output);
    play(*sink, 40);
    expect(sink.queue.count > 0);
    cleared := sink.clears;

    expect(Out.seek(*output, 5000));

    // Back at once: the device queue was dropped, and what it holds now is the new position.
    expect_equal(sink.clears, cleared + 1);
    expect(sink.queue.count > 0);
    expect_equal(sink.queue[0], 5000);
    expect_equal(Out.position(*output), 5000);

    play(*sink, 10);
    expect_equal(sink.heard[sink.heard.count - 10], 5000);
    expect_equal(Out.position(*output), 5010);

    // Nothing from before the seek is left in the ring either: what follows is contiguous.
    settle(*output);
    play(*sink, 500);

    for i: 40..sink.heard.count - 1 expect_equal(sink.heard[i], cast,trunc(s16) (5000 + i - 40));
} @test

seek_while_paused_applies_after_resume :: () {
    sink: Fake_Sink;
    ramp: Ramp;
    output := Out.make_output(as_sink(*sink), as_producer(*ramp), 48000, 1);

    defer Out.close_output(*output);
    defer array_free(sink.queue);
    defer array_free(sink.heard);

    settle(*output);
    play(*sink, 10);
    Out.pause(*output);
    expect(Out.seek(*output, 300));
    expect(Out.is_paused(*output));
    expect_equal(Out.position(*output), 300);
    play(*sink, 100);
    expect_equal(sink.heard.count, 10);

    Out.resume(*output);
    settle(*output);
    play(*sink, 20);
    expect_equal(sink.heard[10], 300);
    expect_equal(sink.heard[29], 319);
} @test

seek_clamps_and_a_refused_seek_changes_nothing :: () {
    sink: Fake_Sink;
    ramp: Ramp;
    output := Out.make_output(as_sink(*sink), as_producer(*ramp), 48000, 1);

    defer Out.close_output(*output);
    defer array_free(sink.queue);
    defer array_free(sink.heard);

    settle(*output);
    play(*sink, 30);
    position := Out.position(*output);
    queued := sink.queue.count;

    ramp.refuse_seek = true;
    expect(!Out.seek(*output, 900));
    expect_equal(Out.position(*output), position);
    expect_equal(sink.queue.count, queued);
    ramp.refuse_seek = false;

    expect(Out.seek(*output, -50));
    expect_equal(Out.position(*output), 0);
    expect_equal(sink.queue[0], 0);
} @test

end_of_stream_finishes_only_after_the_sink_drains :: () {
    sink: Fake_Sink;
    ramp: Ramp;

    ramp.end = 300;

    output := Out.make_output(as_sink(*sink), as_producer(*ramp), 48000, 1);

    defer Out.close_output(*output);
    defer array_free(sink.queue);
    defer array_free(sink.heard);

    for 0..100 Out.feed(*output);

    expect(!Out.is_finished(*output));

    for 0..100 {
        play(*sink, 10);
        Out.feed(*output);
    }

    expect(Out.is_finished(*output));
    expect_equal(sink.heard.count, 300);
    expect_equal(Out.position(*output), 300);

    // Seeking back revives the stream.
    expect(Out.seek(*output, 100));
    expect(!Out.is_finished(*output));
} @test

a_failing_sink_is_reported_and_stops_the_output :: () {
    sink: Fake_Sink;
    ramp: Ramp;
    output := Out.make_output(as_sink(*sink), as_producer(*ramp), 48000, 1);

    defer Out.close_output(*output);
    defer array_free(sink.queue);

    sink.fail_puts = true;
    Out.feed(*output);
    expect(Out.has_failed(*output));

    before := ramp.next;

    Out.feed(*output);
    expect_equal(ramp.next, before);
} @test

push_mode_plays_what_the_caller_writes :: () {
    sink: Fake_Sink;
    output := Out.make_output(as_sink(*sink), .{}, 48000, 1);

    defer Out.close_output(*output);
    defer array_free(sink.queue);
    defer array_free(sink.heard);

    samples := s16.[10, 11, 12, 13, 14];

    expect_equal(Out.write(*output, samples), 5);
    Out.feed(*output);
    play(*sink, 100);
    expect_equal(sink.heard.count, 5);
    expect_equal(sink.heard[4], 14);
    expect_equal(Out.position(*output), 5);

    // A seek with no producer clears what was written and moves the position.
    Out.write(*output, samples);
    expect(Out.seek(*output, 1000));
    expect_equal(Out.position(*output), 1000);
    Out.feed(*output);
    expect_equal(sink.queue.count, 0);
} @test

stereo_frames_stay_together :: () {
    sink: Fake_Sink;
    ramp: Ramp;

    sink.channels = 2;
    ramp.channels = 2;

    output := Out.make_output(as_sink(*sink), as_producer(*ramp), 44100, 2);

    defer Out.close_output(*output);
    defer array_free(sink.queue);
    defer array_free(sink.heard);

    for 0..50 {
        Out.feed(*output);
        play(*sink, 64);
    }

    require(sink.heard.count > 200);
    expect_equal(sink.heard.count % 2, 0);

    for i: 0..sink.heard.count / 2 - 1 {
        expect_equal(sink.heard[i * 2], cast,trunc(s16) i);
        expect_equal(sink.heard[i * 2 + 1], cast,trunc(s16) i);
    }
} @test

// A sink that holds at most eight pieces, each until it has played whole, as a macOS audio queue does.
Slot_Sink :: struct {
    pieces: [8] s64; // unplayed frames of each, the oldest first
    used: s64;
    smallest: s64 = 1000000;
}

slot_put :: (data: *void, samples: [] s16) -> bool {
    sink := cast(*Slot_Sink) data;
    if sink.used == sink.pieces.count return false;

    sink.pieces[sink.used] = samples.count;
    sink.used += 1;
    sink.smallest = min(sink.smallest, samples.count);

    return true;
}

slot_queued :: (data: *void) -> s64 {
    sink := cast(*Slot_Sink) data;
    total: s64;

    for 0..sink.used - 1 total += sink.pieces[it];

    return total;
}

slot_play :: (sink: *Slot_Sink, frames: s64) {
    left := frames;

    while left > 0 && sink.used > 0 {
        step := min(left, sink.pieces[0]);

        sink.pieces[0] -= step;
        left -= step;

        if sink.pieces[0] > 0 break;

        for 1..sink.used - 1 sink.pieces[it - 1] = sink.pieces[it];

        sink.used -= 1;
    }
}

// Ours: a sink that drains a little between feeds is topped up in whole chunks, not in slivers that use up its pieces.
a_slowly_draining_sink_is_given_whole_chunks :: () {
    sink: Slot_Sink;
    ramp := Ramp.{ limit = 100000 };
    output := Out.make_output(.{ *sink, slot_put, slot_queued, fake_clear_nothing, fake_pause_nothing, null }, as_producer(*ramp), 48000, 1);

    defer Out.close_output(*output);

    for 0..499 {
        Out.feed(*output);
        require(!Out.has_failed(*output), "the sink ran out of pieces");
        slot_play(*sink, 30);
    }

    expect_equal(sink.smallest, 480);
    expect(slot_queued(*sink) >= 1440);
} @test

fake_clear_nothing :: (data: *void) {}

fake_pause_nothing :: (data: *void, paused: bool) {}
