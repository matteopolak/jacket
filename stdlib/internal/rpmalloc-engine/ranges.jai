// The address ranges rpmalloc has mapped from the operating system, so that `.IS_THIS_YOURS` can answer for any
// pointer without reading memory that may not be mapped.
//
// Every range the map callback returns is recorded and dropped when the unmap callback releases it. The table is
// fixed-size storage of the module, because the callbacks run inside the allocator and cannot allocate. A map
// that would overflow it fails like an out-of-memory map.
#scope_module

// How many mapped ranges can be live at once. Each holds at least one batch of spans.
MAPPED_RANGE_LIMIT :: 32768;

// Makes room for one more range. Returns false when the table is full.
reserve_mapped_range :: () -> bool {
    lock_ranges();

    defer unlock_ranges();

    if range_count + reserved >= MAPPED_RANGE_LIMIT return false;

    reserved += 1;

    return true;
}

// Gives back a reservation when the map it was made for failed.
cancel_mapped_range :: () {
    lock_ranges();

    defer unlock_ranges();
    reserved -= 1;
}

// Records `[address, address + size)`, using the reservation made before the map. Ranges stay sorted by address.
record_mapped_range :: (address: *void, size: u64) {
    lock_ranges();

    defer unlock_ranges();

    reserved -= 1;
    start := cast(u64) address;
    at := first_range_after(start);
    index := range_count;

    while index > at {
        mapped_ranges[index] = mapped_ranges[index - 1];
        index -= 1;
    }

    mapped_ranges[at] = .{ start, start + size };
    range_count += 1;
}

// Forgets the range that starts at `address`, once the allocator has released it to the operating system.
forget_mapped_range :: (address: *void) {
    lock_ranges();

    defer unlock_ranges();

    start := cast(u64) address;
    at := first_range_after(start) - 1;

    if at < 0 || mapped_ranges[at].start != start return;

    while at < range_count - 1 {
        mapped_ranges[at] = mapped_ranges[at + 1];
        at += 1;
    }

    range_count -= 1;
}

// Whether `address` lies inside a range that rpmalloc has mapped and not yet released.
is_in_mapped_range :: (address: *void) -> bool {
    lock_ranges();

    defer unlock_ranges();

    at := first_range_after(cast(u64) address) - 1;

    return at >= 0 && cast(u64) address < mapped_ranges[at].end;
}

#scope_file
Mapped_Range :: struct {
    start: u64;
    end: u64;
}

mapped_ranges: [MAPPED_RANGE_LIMIT] Mapped_Range;
range_count: s64;
reserved: s64;
ranges_lock: s32;

lock_ranges :: () {
    while true {
        taken, _ := compare_and_swap(*ranges_lock, cast(s32) 0, cast(s32) 1);

        if taken return;
    }
}

unlock_ranges :: () {
    compare_and_swap(*ranges_lock, cast(s32) 1, cast(s32) 0);
}

// The index of the first range that starts after `address`: `range_count` when none does.
first_range_after :: (address: u64) -> s64 {
    low: s64;
    high := range_count;

    while low < high {
        middle := (low + high) / 2;

        if mapped_ranges[middle].start <= address low = middle + 1;
        else high = middle;
    }

    return low;
}
