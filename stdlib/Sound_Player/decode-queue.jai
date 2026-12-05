// Moves page decoding off the mixing thread. Decoders hand pages to `add_decode_queue_item`, one
// worker thread decodes them in order, and `get_next_completed_decode_queue_item` returns the finished
// ones to the player's thread.
//
// A page is "issued" from the moment it is queued until it is collected or forgotten; its start address
// stays in the owner's `issued_start_addresses` for that time. Decoders are never freed while any of
// their pages is issued.

// Whether the decode worker is running.
decode_queue_initted := false;

// The pages that wait to be decoded.
// Sources: [@jblow-stream-2019-09-04-compiler-stuff, 2:00:41], [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 1:05:44], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 0:57:49]
decode_queue: [..] *Cached_Decoder_Page;
// Signalled when a page is added to `decode_queue`.
decode_queue_semaphore: Semaphore;
// Guards `decode_queue`.
// Sources: [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:21:57]
decode_queue_lock: Mutex;
// The decode worker.
decode_queue_thread: Thread;

// The pages the worker has decoded and the player has not taken yet.
// Sources: [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 0:58:31]
completed_queue: [..] *Cached_Decoder_Page;
// Also guards every decoder's `issued_start_addresses`.
// Sources: [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:21:57]
completed_queue_lock: Mutex;

// Starts the decode worker. Does nothing when it is already running. If the thread cannot be created
// `decode_queue_initted` stays false and decoders decode on the spot.
// Sources: [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:21:37], [@jblow-stream-2019-01-29-game-engine-programming-sound-system, 0:59:01], [@jblow-2018-07-26-game-engine-programming-sound-hud, 0:35:06]
init_sound_player_decode_queue :: () {
    if decode_queue_initted return;

    init(*decode_queue_lock);
    init(*completed_queue_lock);
    init(*decode_queue_semaphore);
    worker_should_exit = false;

    if !thread_init(*decode_queue_thread, decode_worker, name = "audio decode") {
        destroy(*decode_queue_lock);
        destroy(*completed_queue_lock);
        destroy(*decode_queue_semaphore);
        return;
    }

    thread_start(*decode_queue_thread);
    decode_queue_initted = true;
}

// Decodes `page` with its owner's `recompute_page` and makes it available to
// `get_next_completed_decode_queue_item`. Runs on the worker thread.
// Sources: [@jblow-stream-2019-09-04-compiler-stuff, 2:00:29], [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:22:02], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 0:53:58]
process_one_page :: (page: *Cached_Decoder_Page) {
    push_allocator(context.default_allocator);
    owner := page.owner;

    owner.recompute_page(owner, page);

    lock(*completed_queue_lock);
    array_add(*completed_queue, page);
    unlock(*completed_queue_lock);
}

// Queues `page` for the worker. The page's `owner` must be set.
// Sources: [@jblow-stream-2025-07-30-temporary-ai-voice-acting-short-stream, 0:49:49], [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:22:02], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 0:06:23]
add_decode_queue_item :: (page: *Cached_Decoder_Page) {
    push_allocator(context.default_allocator);
    assert(decode_queue_initted && page.owner != null);

    lock(*completed_queue_lock);
    array_add(*page.owner.issued_start_addresses, page.start_address);
    unlock(*completed_queue_lock);

    lock(*decode_queue_lock);
    array_add(*decode_queue, page);
    unlock(*decode_queue_lock);

    signal(*decode_queue_semaphore);
}

// Returns the oldest decoded page that has not been collected, or null. After this call the page is no
// longer issued and its data may be read.
// Sources: [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 0:22:12], [@jblow-2018-07-26-game-engine-programming-sound-hud, 1:40:16], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 0:59:31]
get_next_completed_decode_queue_item :: () -> *Cached_Decoder_Page {
    if !decode_queue_initted return null;

    lock(*completed_queue_lock);
    defer unlock(*completed_queue_lock);

    if completed_queue.count == 0 return null;

    page := completed_queue[0];

    array_ordered_remove_by_index(*completed_queue, 0);
    forget_issued_address(page.owner, page.start_address);

    return page;
}

#scope_module

// Returns true while `page` is queued, being decoded, or decoded but not yet collected.
page_work_pending :: (page: *Cached_Decoder_Page) -> bool {
    if !decode_queue_initted || !page.owner return false;

    lock(*completed_queue_lock);
    defer unlock(*completed_queue_lock);

    for address: page.owner.issued_start_addresses if address == page.start_address return true;

    return false;
}

// Waits until the worker is done with `page`, then drops the page from the completed list and from its
// owner's issued addresses. Call it before freeing a page.
forget_page_work :: (page: *Cached_Decoder_Page) {
    if !decode_queue_initted || !page.owner return;

    while worker_holds(page) sleep_milliseconds(1);

    lock(*completed_queue_lock);
    defer unlock(*completed_queue_lock);

    for queued, index: completed_queue if queued == page {
        array_ordered_remove_by_index(*completed_queue, index);
        break;
    }

    forget_issued_address(page.owner, page.start_address);
}

// Lets the worker finish the queued pages, stops it and releases the queue. Pages that were decoded but
// not collected are dropped.
shutdown_decode_queue :: () {
    if !decode_queue_initted return;

    lock(*decode_queue_lock);
    worker_should_exit = true;
    unlock(*decode_queue_lock);

    signal(*decode_queue_semaphore);
    thread_is_done(*decode_queue_thread, -1);
    thread_deinit(*decode_queue_thread);

    // The worker finished everything that was queued; the results are dropped.
    for page: completed_queue forget_issued_address(page.owner, page.start_address);

    destroy(*decode_queue_semaphore);
    destroy(*decode_queue_lock);
    destroy(*completed_queue_lock);

    array_free(decode_queue);
    array_free(completed_queue);
    decode_queue = type_of(decode_queue).{};
    completed_queue = type_of(completed_queue).{};
    decode_queue_initted = false;
}

#scope_file

worker_should_exit := false;
page_in_progress: *Cached_Decoder_Page;

decode_worker :: (thread: *Thread) -> s64 {
    while true {
        wait_for(*decode_queue_semaphore);

        lock(*decode_queue_lock);

        if decode_queue.count == 0 {
            exiting := worker_should_exit;
            unlock(*decode_queue_lock);
            if exiting return 0;
            continue;
        }

        page := decode_queue[0];

        array_ordered_remove_by_index(*decode_queue, 0);
        page_in_progress = page;
        unlock(*decode_queue_lock);

        process_one_page(page);

        lock(*decode_queue_lock);
        page_in_progress = null;
        unlock(*decode_queue_lock);
    }

    return 0;
}

// True while `page` waits in the queue or is being decoded.
worker_holds :: (page: *Cached_Decoder_Page) -> bool {
    lock(*decode_queue_lock);
    defer unlock(*decode_queue_lock);

    if page_in_progress == page return true;
    for queued: decode_queue if queued == page return true;

    return false;
}

// Removes one entry for `address` from the decoder's issued list. The caller holds `completed_queue_lock`.
forget_issued_address :: (decoder: *Cached_Decoder, address: s64) {
    for issued, index: decoder.issued_start_addresses if issued == address {
        array_ordered_remove_by_index(*decoder.issued_start_addresses, index);
        return;
    }
}
