// test: only(.LINUX,.MACOS)
// Reviewed rpmalloc.md ENABLE_GLOBAL_CACHE option, allocator protocol and
// ownership lifetimes. Independent official C cache probes run separately.
#import "Basic";
Default :: #import "internal/rpmalloc-engine";
CachedOff :: #import "internal/rpmalloc-engine"(ENABLE_GLOBAL_CACHE = false);
CachedOffSmall :: #import "internal/rpmalloc-engine"(ENABLE_GLOBAL_CACHE = false, ENABLE_STATISTICS = false);
RawOff :: #import "internal/rpmalloc-engine"(USE_RAW = true, ENABLE_GLOBAL_CACHE = false);
RawOffSmall :: #import "internal/rpmalloc-engine"(USE_RAW = true, ENABLE_GLOBAL_CACHE = false, ENABLE_STATISTICS = false);

#add_context cache_callback_marker: s64;
denied: s64;

deny_map :: (size: s64, offset: *s64) -> *void {
    assert(context.cache_callback_marker == 93);
    assert(size > 0 && offset != null);
    denied += 1;
    return null;
}

deny_unmap :: (address: *void, size: s64, offset: s64, release: s64) {
    assert(false, "a failed mapping must not be unmapped");
}

#load "support/cache-exercise.jai";

main :: () {
    assert(Default.initialize() == 0);
    memory := Default.rpmalloc(64);

    assert(memory != null);
    (cast(*u8) memory)[0] = 91;
    context.cache_callback_marker = 93;
    config: CachedOff.rpmalloc_config_t;
    config.memory_map = deny_map;
    config.memory_unmap = deny_unmap;
    assert(CachedOff.initialize_config(*config) != 0);
    assert(denied > 0 && !CachedOff.is_initialized());
    assert(Default.is_initialized() && (cast(*u8) memory)[0] == 91);
    cache_exercise(CachedOff.rpmalloc_allocator_proc);
    cache_exercise(CachedOffSmall.rpmalloc_allocator_proc);
    cache_exercise(RawOff.rpmalloc_allocator_proc);
    cache_exercise(RawOffSmall.rpmalloc_allocator_proc);

    guarded: struct {
        before: u64 = 0x123;
        stats: CachedOff.rpmalloc_global_statistics_t;
        after: u64 = 0x456;
    };

    CachedOff.global_statistics(*guarded.stats);
    assert(guarded.before == 0x123 && guarded.after == 0x456);
    assert(guarded.stats.cached == 0);
    assert(guarded.stats.mapped > 0);
    CachedOff.finalize();
    CachedOffSmall.finalize();
    RawOff.finalize();
    RawOffSmall.finalize();
    assert(Default.is_initialized() && (cast(*u8) memory)[0] == 91);
    Default.rpfree(memory);
    Default.finalize();
}

// Ours: checks our rpmalloc engine and its bridges

//= exit 0
