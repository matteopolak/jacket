// PCRE2 with its JIT, UTF and UCP on.
// A C-ABI shim (native/cpp or native/rust, built by native/build.py) bound with #foreign; see native-common.jai.
#import "Basic";
#import "Extensions/Testing";

pcre2_shim :: #library,system "regexshim_pcre2";

pcre2_compile :: (pattern: s32, text: *u8, length: u64) -> *void #foreign pcre2_shim "shim_pcre2_compile";
pcre2_free :: (re: *void) #foreign pcre2_shim "shim_pcre2_free";
pcre2_count_all :: (re: *void, text: *u8, length: u64) -> s64 #foreign pcre2_shim "shim_pcre2_count_all";
pcre2_match :: (re: *void, text: *u8, length: u64, captures: s32) -> s32 #foreign pcre2_shim "shim_pcre2_match";

pcre2_engine :: Engine.{
    compile = (pattern: int) -> *void {
        text := PATTERNS[pattern];
        return pcre2_compile(cast(s32) pattern, text.data, cast(u64) text.count);
    },
    free = (re: *void) {
        pcre2_free(re);
    },
    count_all = (re: *void, text: string) -> int {
        return cast(int) pcre2_count_all(re, text.data, cast(u64) text.count);
    },
    match = (re: *void, text: string, captures: bool) -> bool {
        return pcre2_match(re, text.data, cast(u64) text.count, cast(s32) captures) != 0;
    },
};

pcre2_patterns: Native_Patterns;

log_parse__pcre2 :: (b: *Bench) {
    native_log_parse(b, *pcre2_engine, *pcre2_patterns);
} @bench

log_filter__pcre2 :: (b: *Bench) {
    native_log_filter(b, *pcre2_engine, *pcre2_patterns);
} @bench

extract_emails__pcre2 :: (b: *Bench) {
    native_find(b, *pcre2_engine, *pcre2_patterns, EMAIL);
} @bench

extract_urls__pcre2 :: (b: *Bench) {
    native_find(b, *pcre2_engine, *pcre2_patterns, URL);
} @bench

search_names__pcre2 :: (b: *Bench) {
    native_find(b, *pcre2_engine, *pcre2_patterns, NAMES);
} @bench

search_ing__pcre2 :: (b: *Bench) {
    native_find(b, *pcre2_engine, *pcre2_patterns, ING);
} @bench

compile_email__pcre2 :: (b: *Bench) {
    native_compile(b, *pcre2_engine);
} @bench
