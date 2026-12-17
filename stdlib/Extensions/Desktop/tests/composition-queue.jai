// test: only(.LINUX)
// The composition queue is platform-independent: native callbacks queue text, and each frame's
// pump moves it into composition_events ordered against Input.events_this_frame.
#load "../module.jai";

owned :: (text: string) -> string {
    return copy_string(text);
}

main :: () {
    first: WT.Window_Type = 1;
    second: WT.Window_Type = 2;

    // Outside a pump, callbacks are retained for the next frame and keep their defaults.
    pumping_events = false;
    queue_composition(first, owned("か"), false, false);
    queue_composition(second, owned("b"), true, false);
    queue_composition(first, owned(""), false, true);
    assert(pending_composition.count == 3 && composition_events.count == 0);
    assert(pending_composition[0].cursor == -1 && pending_composition[0].window == first);
    assert(pending_composition[1].commit && !pending_composition[1].cancel);
    assert(pending_composition[2].cancel && !pending_composition[2].commit);

    // The next pump takes them in order at position zero and clears the pending queue.
    begin_desktop_events();
    assert(pumping_events && pending_composition.count == 0);
    assert(composition_events.count == 3);
    assert(composition_events[0].text == "か" && composition_events[1].text == "b");
    assert(composition_events[1].window == second && composition_events[2].cancel);

    for composition_events assert(it.position == 0);

    // During a pump, an event is ordered after the ordinary events already received.
    if !I.events_this_frame.allocator.proc I.events_this_frame.allocator = context.default_allocator;

    array_add(*I.events_this_frame, .{ type = .TEXT_INPUT, utf32 = 65 });
    array_add(*I.events_this_frame, .{ type = .TEXT_INPUT, utf32 = 66 });
    queue_composition(first, owned("かな"), false, false, 3);
    assert(composition_events.count == 4 && pending_composition.count == 0);
    assert(composition_events[3].position == 2 && composition_events[3].cursor == 3);

    // A pump discards the previous frame's events and frees their text.
    I.events_this_frame.count = 0;
    begin_desktop_events();
    assert(composition_events.count == 0);

    // detach_text_input drops only the detached window's events, from both queues.
    queue_composition(first, owned("a"), false, false);
    queue_composition(second, owned("b"), false, false);
    queue_composition(first, owned("c"), true, false);
    pumping_events = false;
    queue_composition(first, owned("d"), false, false);
    queue_composition(second, owned("e"), false, false);
    detach_text_input(first);
    assert(composition_events.count == 1 && composition_events[0].text == "b");
    assert(pending_composition.count == 1 && pending_composition[0].text == "e");

    // Detaching the last window releases both arrays.
    detach_text_input(second);
    assert(composition_events.count == 0 && composition_events.data == null);
    assert(pending_composition.count == 0 && pending_composition.data == null);

    // Detaching a window with nothing queued is harmless.
    detach_text_input(first);
    assert(composition_events.count == 0 && pending_composition.count == 0);
}

//= exit 0
