// What the native regex benchmarks (benches/native-<library>.jai) have in common. Each of those files binds one
// C-ABI shim (native/cpp, native/rust; built by native/build.py) and hands the same workloads as regex.jai an `Engine`:
// the texts, the patterns and the expected counts are regex.jai's, so a native engine that finds another number
// stops the run.
//
// The shims are not Jacket code and run in the benchmark's own process; library_compare.py builds them and links
// them in only for the libraries named in `--libraries`, so only those files stay in the project.

Engine :: struct {
    compile: (pattern: int) -> *void;       // null when the engine rejects the pattern
    free: (re: *void);
    count_all: (re: *void, text: string) -> int;
    match: (re: *void, text: string, captures: bool) -> bool;
}

Native_Patterns :: [PATTERNS.count] *void;

native_prepare :: (engine: *Engine, handles: *Native_Patterns) {
    prepare();

    for pattern, index: PATTERNS {
        if handles.*[index] continue;

        handles.*[index] = engine.compile(index);
        assert(handles.*[index] != null, "an engine could not compile %", pattern);
    }
}

native_lines :: (engine: *Engine, re: *void, captures: bool) -> int {
    count := 0;
    for line: lines if engine.match(re, line, captures) count += 1;
    return count;
}

// `b` loops here, not through regex.jai's `over`, because that one takes a closure without captures.
native_run :: (b: *Bench, engine: *Engine, handles: *Native_Patterns, pattern: int, bytes: int, find_all: bool, captures: bool) {
    native_prepare(engine, handles);
    set_bytes(b, bytes);

    re := handles.*[pattern];
    want := compiled[pattern].expected;

    for b {
        if find_all {
            require_count(engine.count_all(re, black_box(prose)), want);
        } else {
            require_count(native_lines(engine, re, captures), want);
        }
    }
}

native_log_parse :: (b: *Bench, engine: *Engine, handles: *Native_Patterns) {
    native_run(b, engine, handles, LOG, log_bytes, false, true);
}

native_log_filter :: (b: *Bench, engine: *Engine, handles: *Native_Patterns) {
    native_run(b, engine, handles, ERROR, log_bytes, false, false);
}

native_find :: (b: *Bench, engine: *Engine, handles: *Native_Patterns, pattern: int) {
    native_run(b, engine, handles, pattern, prose.count, true, false);
}

native_compile :: (b: *Bench, engine: *Engine) {
    prepare();
    set_bytes(b, EMAIL_PATTERN.count);

    for b {
        re := engine.compile(EMAIL);

        black_box(re);
        engine.free(re);
        require_count(cast(int) (re != null), 1);
    }
}
