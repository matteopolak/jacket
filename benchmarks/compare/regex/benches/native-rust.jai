// Rust regex 1.13 (regex::bytes::Regex), the crate's default engine mix: lazy DFA, one-pass, bounded backtracker, Pike VM. `\w` and `\b` are Unicode.
// A C-ABI shim (native/cpp or native/rust, built by native/build.py) bound with #foreign; see native-common.jai.
#import "Basic";
#import "Extensions/Testing";

rust_shim :: #library,system "regexshim_rust";

rust_compile :: (pattern: s32, text: *u8, length: u64) -> *void #foreign rust_shim "shim_rust_compile";
rust_free :: (re: *void) #foreign rust_shim "shim_rust_free";
rust_count_all :: (re: *void, text: *u8, length: u64) -> s64 #foreign rust_shim "shim_rust_count_all";
rust_match :: (re: *void, text: *u8, length: u64, captures: s32) -> s32 #foreign rust_shim "shim_rust_match";

rust_engine :: Engine.{
    compile = (pattern: int) -> *void {
        text := PATTERNS[pattern];
        return rust_compile(cast(s32) pattern, text.data, cast(u64) text.count);
    },
    free = (re: *void) {
        rust_free(re);
    },
    count_all = (re: *void, text: string) -> int {
        return cast(int) rust_count_all(re, text.data, cast(u64) text.count);
    },
    match = (re: *void, text: string, captures: bool) -> bool {
        return rust_match(re, text.data, cast(u64) text.count, cast(s32) captures) != 0;
    },
};

rust_patterns: Native_Patterns;

log_parse__rust :: (b: *Bench) {
    native_log_parse(b, *rust_engine, *rust_patterns);
} @bench

log_filter__rust :: (b: *Bench) {
    native_log_filter(b, *rust_engine, *rust_patterns);
} @bench

extract_emails__rust :: (b: *Bench) {
    native_find(b, *rust_engine, *rust_patterns, EMAIL);
} @bench

extract_urls__rust :: (b: *Bench) {
    native_find(b, *rust_engine, *rust_patterns, URL);
} @bench

search_names__rust :: (b: *Bench) {
    native_find(b, *rust_engine, *rust_patterns, NAMES);
} @bench

search_ing__rust :: (b: *Bench) {
    native_find(b, *rust_engine, *rust_patterns, ING);
} @bench

compile_email__rust :: (b: *Bench) {
    native_compile(b, *rust_engine);
} @bench
