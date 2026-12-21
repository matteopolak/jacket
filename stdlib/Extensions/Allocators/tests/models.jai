// Random sequences of operations on each pool and the offset allocator, checked against a plain model of what should be
// live. The sequences are strings, so the property tests and the stdlib fuzzer (`fuzz/stdlib/properties/Allocators.jai`)
// share these checks. Each procedure asserts when the allocator disagrees with its model.
#import "Basic";
#import "Extensions/Allocators";

// The bytes of a string, one at a time; 0 once they run out.
Model_Ops :: struct {
    text: string;
    next: s64;
}

ops_take :: (ops: *Model_Ops) -> u8 {
    if ops.next >= ops.text.count return 0;

    value := ops.text[ops.next];
    ops.next += 1;
    return value;
}

ops_more :: (ops: *Model_Ops) -> bool {
    return ops.next < ops.text.count;
}

// Allocation, freeing, double and foreign frees, and reset on an object pool: live slots never overlap, keep their
// contents, and are the only slots `free` accepts.
model_object_pool :: (text: string) {
    storage: [512] u8;
    pool: Object_Pool(s64);

    capacity := init_in_memory(*pool, storage.data, storage.count);

    assert(capacity > 8, "the storage holds slots");

    live: [..] *s64;
    tags: [..] s64;
    dead: [..] *s64;

    defer {
        array_free(live);
        array_free(tags);
        array_free(dead);
    }

    ops := Model_Ops.{ text = text };
    counter: s64 = 1;

    while ops_more(*ops) {
        byte := ops_take(*ops);
        kind := byte % 6;

        if kind <= 1 {
            slot := allocate(*pool);

            if cast(s64) live.count == capacity {
                assert(slot == null, "a full pool returns null");
            } else {
                assert(slot != null, "a pool with free slots allocates");
                assert(slot.* == 0, "a new object has the defaults");

                for live assert(it != slot, "a slot is handed out once");

                slot.* = counter;
                array_add(*live, slot);
                array_add(*tags, counter);
                counter += 1;
            }
        } else if kind <= 3 {
            if live.count > 0 {
                index := (byte / 6) % cast(u8) live.count;
                slot := live[index];

                assert(slot.* == tags[index], "a live object keeps its contents");
                assert(owns(*pool, slot), "a live slot is owned");
                assert(free(*pool, slot), "a live slot frees");
                assert(!owns(*pool, slot));

                array_add(*dead, slot);
                live[index] = live[live.count - 1];
                tags[index] = tags[tags.count - 1];
                live.count -= 1;
                tags.count -= 1;
            }
        } else if kind == 4 {
            foreign: s64;

            assert(!free(*pool, *foreign), "a pointer from elsewhere is rejected");

            // A freed slot is rejected unless it has been handed out again.
            if dead.count > 0 {
                candidate := dead[(byte / 6) % cast(u8) dead.count];
                reused := false;

                for live if it == candidate reused = true;
                if !reused assert(!free(*pool, candidate), "a freed slot does not free again");
            }
        } else if byte >= 240 {
            for live array_add(*dead, it);
            live.count = 0;
            tags.count = 0;
            reset(*pool);
        }

        stats := statistics(*pool);

        assert(stats.live == live.count, "live count matches");
        assert(stats.capacity == capacity);
        assert(stats.high_water >= stats.live && stats.high_water <= capacity);

        for live {
            assert(it.* == tags[it_index], "every live object keeps its contents");
            assert(cast(*u8) it >= storage.data && cast(*u8) (it + 1) <= storage.data + storage.count, "inside the memory");
        }
    }

    for live assert(free(*pool, it), "everything frees");

    assert(statistics(*pool).live == 0, "everything released");
}

// Adding, releasing, reading through stale handles, iteration and reset on a handle pool, with a low generation limit so
// slots retire during the run: stale handles never reach an item, and live ones always do.
model_handle_pool :: (text: string) {
    storage: [512] u8;
    pool: Handle_Pool(s64);

    ops := Model_Ops.{ text = text };

    // The first byte picks how soon slots retire: they serve between 1 and 16 items.
    pool.generation_limit = 2 * cast(u32) (ops_take(*ops) % 16) + 1;

    capacity := init_in_memory(*pool, storage.data, storage.count);

    assert(capacity > 8, "the storage holds slots");

    live: [..] Handle(s64);
    values: [..] s64;
    stale: [..] Handle(s64);

    defer {
        array_free(live);
        array_free(values);
        array_free(stale);
    }

    counter: s64 = 1;

    while ops_more(*ops) {
        byte := ops_take(*ops);
        kind := byte % 6;

        if kind <= 1 {
            handle, item := add(*pool, counter);
            usable := capacity - statistics(*pool).retired - cast(s64) live.count;

            if is_null(handle) {
                assert(item == null);
                assert(usable == 0, "add fails only when every slot is live or retired");
            } else {
                assert(item != null && item.* == counter, "the new item holds its value");
                for live assert(it != handle, "no two live handles are equal");
                for stale assert(it != handle, "a stale handle is never handed out again");

                array_add(*live, handle);
                array_add(*values, counter);
                counter += 1;
            }
        } else if kind <= 3 {
            if live.count > 0 {
                index := (byte / 6) % cast(u8) live.count;
                handle := live[index];

                assert(release(*pool, handle), "a live handle releases");
                assert(!release(*pool, handle), "and only once");

                array_add(*stale, handle);
                live[index] = live[live.count - 1];
                values[index] = values[values.count - 1];
                live.count -= 1;
                values.count -= 1;
            }
        } else if kind == 4 {
            if stale.count > 0 {
                handle := stale[(byte / 6) % cast(u8) stale.count];

                assert(get(*pool, handle) == null && !contains(*pool, handle) && !release(*pool, handle), "a stale handle finds nothing");
            }

            assert(get(*pool, .{}) == null && !release(*pool, .{}), "the null handle finds nothing");
        } else if byte >= 240 {
            for live array_add(*stale, it);
            live.count = 0;
            values.count = 0;
            reset(*pool);
        }

        assert(statistics(*pool).count == live.count, "count matches");

        view := items(*pool);

        assert(view.count == live.count);

        for live {
            found := get(*pool, it);

            assert(found != null && found.* == values[it_index], "a live handle reads its value");
        }

        for *view {
            item := it;
            handle := handle_at(*pool, it_index);
            member := false;

            for live if it == handle member = true;

            assert(member && get(*pool, handle) == item, "dense items belong to live handles");
        }

        for stale assert(get(*pool, it) == null, "a stale handle stays stale");
    }
}
