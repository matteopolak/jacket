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

// Allocation with sizes and alignments, freeing, double frees, and reset on an offset allocator: live ranges never
// overlap and stay inside the range, are aligned, and all free space is accounted for.
model_offset_allocator :: (text: string) {
    SIZE :: 4096;

    table: [48] Offset_Block;
    heap: Offset_Allocator;

    assert(init_in_memory(*heap, SIZE, table.data, table.count * size_of(Offset_Block)));

    live: [..] Offset_Range;
    stale: [..] Offset_Range;

    defer {
        array_free(live);
        array_free(stale);
    }

    ops := Model_Ops.{ text = text };

    while ops_more(*ops) {
        byte := ops_take(*ops);
        kind := byte % 8;

        if kind <= 3 {
            parameter := ops_take(*ops);
            size: s64 = 1 + (cast(s64) parameter * cast(s64) (byte / 8 + 1)) % 300;
            alignment: s64 = cast(s64) 1 << cast(u64) ((byte / 8) % 7); // 1 to 64

            range, ok := allocate(*heap, size, alignment);

            if ok {
                assert(range.size == size && range.offset % alignment == 0, "a range has the size and alignment asked for");
                assert(range.offset >= 0 && range.offset + range.size <= SIZE, "a range lies inside the buffer");

                for live assert(range.offset + range.size <= it.offset || it.offset + it.size <= range.offset, "ranges do not overlap");

                array_add(*live, range);
            } else {
                stats := statistics(*heap);
                room := stats.blocks_capacity - stats.blocks_used;

                // A request fails only when no block is big enough (a request is searched one size class up, a 16th
                // larger, with room for padding), or the table of blocks is full.
                assert(room < 2 || stats.largest_free * 16 < (size + alignment) * 17 + 256, "an allocation that fits is not refused");
            }
        } else if kind <= 5 {
            if live.count > 0 {
                index := (byte / 8) % cast(u8) live.count;
                range := live[index];

                assert(free(*heap, range), "a live range frees");
                assert(!free(*heap, range), "and only once");

                array_add(*stale, range);
                live[index] = live[live.count - 1];
                live.count -= 1;
            }
        } else if kind == 6 {
            if stale.count > 0 assert(!free(*heap, stale[(byte / 8) % cast(u8) stale.count]), "a freed range does not free again");
        } else if byte >= 248 {
            for live array_add(*stale, it);
            live.count = 0;
            reset(*heap);
        }

        assert(check(*heap), "the bookkeeping is consistent");

        stats := statistics(*heap);
        used: s64;

        for live used += it.size;

        assert(stats.used == used && stats.allocations == live.count, "totals match the live ranges");
        assert(stats.free == SIZE - used, "free space is what is left");
        assert(stats.largest_free <= stats.free, "the largest free block fits in the free space");
    }

    for live assert(free(*heap, it), "everything frees");

    assert(check(*heap));

    stats := statistics(*heap);

    assert(stats.used == 0 && stats.free_blocks == 1 && stats.largest_free == SIZE, "freeing everything leaves one free block");
}

#if (OS == .LINUX || OS == .MACOS || OS == .WINDOWS) && (CPU == .X64 || CPU == .ARM64) {
    // A block of the rpmalloc 2.0 model: `owner` is 0 for the thread's own heap, else a private heap.
    Model_Block :: struct {
        data: *u8;
        size: s64;
        tag: u8;
        owner: s64;
    }

    // A size over every kind of block, from empty to mapped on its own.
    model_block_size :: (byte: u8) -> s64 {
        value := cast(s64) byte;

        if value < 128 return value;
        if value < 200 return (value - 127) * 97;
        if value < 248 return (value - 199) * 20000;

        return 2 * 1024 * 1024 + (value - 248) * 300000;
    }

    model_block_holds :: (block: Model_Block) -> bool {
        step := ifx block.size > 4096 then cast(s64) 509 else 1;
        index: s64;

        while index < block.size {
            if block.data[index] != block.tag return false;
            index += step;
        }

        return block.size == 0 || block.data[block.size - 1] == block.tag;
    }

    // Allocation, aligned allocation, resizing, freeing and heap release on rpmalloc 2.0 and two private heaps: live
    // blocks never overlap and keep their contents, and releasing a heap leaves every other block alone.
    model_rpmalloc2 :: (text: string) {
        heaps: [2] Rpmalloc2_Heap;
        live: [..] Model_Block;

        defer {
            for live if it.owner == 0 rpmalloc2_proc(.FREE, 0, 0, it.data, null);
            for *heaps free(it);
            array_free(live);
        }

        ops := Model_Ops.{ text = text };
        tag: u8;

        while ops_more(*ops) {
            byte := ops_take(*ops);
            kind := byte % 8;
            owner := cast(s64) (byte / 8) % 3;
            data: *void;

            if owner > 0 {
                heap := *heaps[owner - 1];

                if heap.handle == null assert(init(heap), "a heap sets up");
                data = heap;
            }

            if kind <= 3 {
                size := model_block_size(ops_take(*ops));
                alignment: s64 = 16;
                block: *u8;

                if kind == 3 {
                    alignment = cast(s64) 1 << cast(u64) ((byte / 24) % 11); // 1 to 1024
                    block = rpmalloc2_allocate_aligned(size, alignment, cast(*Rpmalloc2_Heap) data);
                } else {
                    block = rpmalloc2_proc(.ALLOCATE, size, 0, null, data);
                }

                assert(block != null, "allocation succeeds");
                assert((cast(u64) block) % cast(u64) alignment == 0, "a block is aligned");
                assert(rpmalloc2_usable_size(block) >= size, "a block holds what was asked for");

                for live assert(block + max(size, 1) <= it.data || it.data + max(it.size, 1) <= block, "blocks do not overlap");

                tag += 1;
                memset(block, tag, size);
                array_add(*live, .{ block, size, tag, owner });
            } else if kind <= 5 {
                if live.count > 0 {
                    index := (byte / 8) % cast(u8) live.count;
                    block := live[index];

                    assert(model_block_holds(block), "a live block keeps its contents");

                    // Any allocator frees any block.
                    rpmalloc2_proc(.FREE, 0, 0, block.data, null);
                    live[index] = live[live.count - 1];
                    live.count -= 1;
                }
            } else if kind == 6 {
                if live.count > 0 {
                    block := *live[(byte / 8) % cast(u8) live.count];
                    size := model_block_size(ops_take(*ops));
                    old := cast(*void) null;

                    // Resized by the heap it came from, so that releasing that heap still covers it.
                    if block.owner > 0 old = *heaps[block.owner - 1];

                    moved := cast(*u8) rpmalloc2_proc(.RESIZE, size, block.size, block.data, old);

                    assert(moved != null, "a resize succeeds");

                    kept := block.*;
                    kept.data = moved;
                    kept.size = min(size, block.size);
                    assert(model_block_holds(kept), "a resize keeps the contents");

                    block.data = moved;
                    block.size = size;
                    memset(moved, block.tag, size);
                }
            } else if owner > 0 && byte >= 128 {
                free(*heaps[owner - 1]);

                index := 0;

                while index < live.count {
                    if live[index].owner == owner {
                        live[index] = live[live.count - 1];
                        live.count -= 1;
                    } else {
                        index += 1;
                    }
                }
            }

            for live assert(model_block_holds(it), "every live block keeps its contents");
        }
    }
}
