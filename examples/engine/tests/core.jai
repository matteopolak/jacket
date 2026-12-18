#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";

jobs_cover_every_item_once :: (t: *Test) {
    jobs: Jobs;

    start(*jobs, 3);
    defer close(*jobs);
    hits := NewArray(10_000, s32);

    defer array_free(hits);

    for round: 0..19 {
        parallel_for(*jobs, hits.count, 97, hits.data, (data: *void, first: s64, count: s64) {
            h := cast(*s32) data;
            for first..first + count - 1 h[it] += 1;
        });
    }

    for hits assert(it == 20);

    assert(jobs.stats.jobs == 20 && jobs.stats.batches == 20 * ((10_000 + 96) / 97));
} @test

counting_allocator_counts :: (t: *Test) {
    counting: Counting_Allocator;
    counting.backing = context.allocator;

    {
        push_allocator(as_allocator(*counting));
        a: [..] int;
        for 0..99 array_add(*a, it);
        array_free(a);
    }

    assert(counting.counters.allocations >= 1 && counting.counters.frees >= 1);
} @test

frame_arena_reuses_memory :: (t: *Test) {
    memory: Engine_Memory;
    memory.frame_capacity = 1 << 16;
    init(*memory);
    defer fini(*memory);

    for frame: 0..9 {
        list: [..] Vec3;
        list.allocator = frame_allocator(*memory);
        for 0..499 array_add(*list, Vec3.{ 1, 1, 1 });
        next_frame(*memory);
    }

    _, high := frame_usage(*memory);

    assert(memory.overflowed == 0 && high > 0);
} @test

profiler_records_history :: (t: *Test) {
    p: Profiler;

    active_profiler = *p;

    defer {
        active_profiler = null;
        free(*p);
    }

    for 0..299 {
        begin_frame(*p);

        {
            profile_zone("update");
            count(.ENTITIES_UPDATED, it);
        }

        end_frame(*p);
    }

    frames := recent_frames(*p, 10);

    assert(frames.count == 10 && frames[9].counters[Counter.ENTITIES_UPDATED] == 299);
    _, low, high := counter_stats(*p, .ENTITIES_UPDATED, 10);

    assert(low == 290 && high == 299);
    assert(counter_label(.PHYSICS_PAIRS_TESTED) == "physics pairs tested");
} @test
