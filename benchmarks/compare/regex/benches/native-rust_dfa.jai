// Rust regex-automata's dense DFA, unanchored, leftmost-first. It has no captures: the log workload runs its pattern as a match test.
// A C-ABI shim (native/cpp or native/rust, built by native/build.py) bound with #foreign; see native-common.jai.
#import "Basic";
#import "Extensions/Testing";

rust_dfa_shim :: #library,system "regexshim_rust";

rust_dfa_compile :: (pattern: s32, text: *u8, length: u64) -> *void #foreign rust_dfa_shim "shim_rust_dfa_compile";
rust_dfa_free :: (re: *void) #foreign rust_dfa_shim "shim_rust_dfa_free";
rust_dfa_count_all :: (re: *void, text: *u8, length: u64) -> s64 #foreign rust_dfa_shim "shim_rust_dfa_count_all";
rust_dfa_match :: (re: *void, text: *u8, length: u64, captures: s32) -> s32 #foreign rust_dfa_shim "shim_rust_dfa_match";

rust_dfa_engine :: Engine.{
    compile = (pattern: int) -> *void {
        text := PATTERNS[pattern];
        return rust_dfa_compile(cast(s32) pattern, text.data, cast(u64) text.count);
    },
    free = (re: *void) {
        rust_dfa_free(re);
    },
    count_all = (re: *void, text: string) -> int {
        return cast(int) rust_dfa_count_all(re, text.data, cast(u64) text.count);
    },
    match = (re: *void, text: string, captures: bool) -> bool {
        return rust_dfa_match(re, text.data, cast(u64) text.count, cast(s32) captures) != 0;
    },
};

rust_dfa_patterns: Native_Patterns;

log_parse__rust_dfa :: (b: *Bench) {
    native_log_parse(b, *rust_dfa_engine, *rust_dfa_patterns);
} @bench

log_filter__rust_dfa :: (b: *Bench) {
    native_log_filter(b, *rust_dfa_engine, *rust_dfa_patterns);
} @bench

extract_emails__rust_dfa :: (b: *Bench) {
    native_find(b, *rust_dfa_engine, *rust_dfa_patterns, EMAIL);
} @bench

extract_urls__rust_dfa :: (b: *Bench) {
    native_find(b, *rust_dfa_engine, *rust_dfa_patterns, URL);
} @bench

search_names__rust_dfa :: (b: *Bench) {
    native_find(b, *rust_dfa_engine, *rust_dfa_patterns, NAMES);
} @bench

search_ing__rust_dfa :: (b: *Bench) {
    native_find(b, *rust_dfa_engine, *rust_dfa_patterns, ING);
} @bench

compile_email__rust_dfa :: (b: *Bench) {
    native_compile(b, *rust_dfa_engine);
} @bench
