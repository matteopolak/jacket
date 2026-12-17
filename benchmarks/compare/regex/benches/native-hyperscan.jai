// Hyperscan (Vectorscan on Arm), UTF-8 and UCP, leftmost matches. It has no captures, so the log workload runs the pattern as a match test.
// A C-ABI shim (native/cpp or native/rust, built by native/build.py) bound with #foreign; see native-common.jai.
#import "Basic";
#import "Extensions/Testing";

hyperscan_shim :: #library,system "regexshim_hyperscan";

hyperscan_compile :: (pattern: s32, text: *u8, length: u64) -> *void #foreign hyperscan_shim "shim_hyperscan_compile";
hyperscan_free :: (re: *void) #foreign hyperscan_shim "shim_hyperscan_free";
hyperscan_count_all :: (re: *void, text: *u8, length: u64) -> s64 #foreign hyperscan_shim "shim_hyperscan_count_all";
hyperscan_match :: (re: *void, text: *u8, length: u64, captures: s32) -> s32 #foreign hyperscan_shim "shim_hyperscan_match";

hyperscan_engine :: Engine.{
    compile = (pattern: int) -> *void {
        text := PATTERNS[pattern];
        return hyperscan_compile(cast(s32) pattern, text.data, cast(u64) text.count);
    },
    free = (re: *void) {
        hyperscan_free(re);
    },
    count_all = (re: *void, text: string) -> int {
        return cast(int) hyperscan_count_all(re, text.data, cast(u64) text.count);
    },
    match = (re: *void, text: string, captures: bool) -> bool {
        return hyperscan_match(re, text.data, cast(u64) text.count, cast(s32) captures) != 0;
    },
};

hyperscan_patterns: Native_Patterns;

log_parse__hyperscan :: (b: *Bench) {
    native_log_parse(b, *hyperscan_engine, *hyperscan_patterns);
} @bench

log_filter__hyperscan :: (b: *Bench) {
    native_log_filter(b, *hyperscan_engine, *hyperscan_patterns);
} @bench

extract_emails__hyperscan :: (b: *Bench) {
    native_find(b, *hyperscan_engine, *hyperscan_patterns, EMAIL);
} @bench

extract_urls__hyperscan :: (b: *Bench) {
    native_find(b, *hyperscan_engine, *hyperscan_patterns, URL);
} @bench

search_names__hyperscan :: (b: *Bench) {
    native_find(b, *hyperscan_engine, *hyperscan_patterns, NAMES);
} @bench

search_ing__hyperscan :: (b: *Bench) {
    native_find(b, *hyperscan_engine, *hyperscan_patterns, ING);
} @bench

compile_email__hyperscan :: (b: *Bench) {
    native_compile(b, *hyperscan_engine);
} @bench
